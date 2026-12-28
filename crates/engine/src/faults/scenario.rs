//! Pieces of music, played through the real composer and mixer.

use std::{
    fmt::{self, Display, Formatter},
    iter,
    ops::Range,
    thread,
};

use crate::{
    audio::{BLOCK, Gain, Rate, SAMPLE_RATE},
    chance::Chance,
    composition::Composition,
    element::Element,
    event::{Event, Note, NoteId, TimedEvent, Velocity},
    harmony::{Chord, HarmonicPlan, Pitch, PitchClass},
    instruments::InstrumentId,
    mixer::{BusId, Mixer},
    scenes::{Amount, ControlChange, Controls, LevelRange, Scene},
    test_sound::Recording,
    time::{SampleTime, Tempo, seconds},
    transport::Transport,
};

/// Seconds that are played before a stretch and not judged, so that echoes, the reverb and long
/// notes from before it are there.
const LEAD_IN: u32 = 12;

/// Everything that decides what is heard in a stretch of music.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Scenario {
    pub(super) seed: u32,
    pub(super) scene: Scene,
    /// What the listener sets before the first sound.
    pub(super) changes: Vec<ControlChange>,
    /// Where the stretch starts, in seconds.
    pub(super) start: u32,
    /// How long it is, in seconds.
    pub(super) length: u32,
}

impl Scenario {
    /// A scene as it is.
    pub(super) const fn new(scene: Scene, seed: u32, start: u32, length: u32) -> Self {
        Self {
            seed,
            scene,
            changes: Vec::new(),
            start,
            length,
        }
    }

    /// Plays the stretch.
    pub(super) fn play(&self) -> Stretch {
        let mut music = Composition::new(self.seed, self.scene.controls());
        for &change in &self.changes {
            music.apply(change).expect("a valid change");
        }
        let start = SampleTime(seconds(self.start));
        let lead_in = SampleTime(seconds(self.start.saturating_sub(LEAD_IN)));
        while music.time() < lead_in {
            music.write();
        }
        let playing = music.playing().without_short_notes();

        let chance = Chance::new(self.seed);
        let controls = music.steering().set().controls;
        Score::new(
            chance,
            controls,
            [music.time(), start],
            playing.events(music.time()),
            self.length,
            || {
                let block = music.write();
                Bar {
                    now: block.start,
                    controls: block.controls,
                    events: block.events.to_vec(),
                }
            },
        )
        .play()
    }
}

/// A note that a test gives: the seconds at which it begins and ends, and its key.
pub(super) type GivenNote = (f64, f64, u8);

/// Notes that a test gives, played through the real mixer, for a fault that needs certain ones. The
/// composer would play others as soon as anything about it changes.
#[derive(Debug, Clone)]
pub(super) struct Passage {
    controls: Controls,
    /// How long it is, in seconds.
    length: u32,
    events: Vec<TimedEvent>,
}

impl Passage {
    /// The controls of a scene over one chord. Only elements that get notes are switched on.
    pub(super) fn new(scene: Scene, chord: Chord, length: u32) -> Self {
        let mut controls = scene.controls();
        for (_, level) in controls.levels.iter_mut() {
            *level = LevelRange::new(amount(0), amount(0)).expect("a valid range");
        }
        let end = SampleTime(seconds(length));
        let harmony = HarmonicPlan {
            key: controls.key,
            mode: controls.mode,
            chord,
            chord_ends: end,
            next: chord,
            next_ends: end,
        };
        let harmony = TimedEvent {
            time: SampleTime(0),
            event: Event::Harmony(harmony),
        };
        Self {
            controls,
            length,
            events: vec![harmony],
        }
    }

    /// The same with an instrument at this level that plays these notes.
    pub(super) fn with(
        mut self,
        instrument: InstrumentId,
        level: u16,
        notes: impl IntoIterator<Item = GivenNote>,
    ) -> Self {
        let element = instrument.definition().element;
        let level = LevelRange::new(amount(level), amount(level));
        self.controls.levels[element] = level.expect("a valid range");
        self.events.push(TimedEvent {
            time: SampleTime(0),
            event: Event::Instrument {
                element,
                instrument,
                gradual: false,
            },
        });
        for (from, to, key) in notes {
            let id = NoteId(self.events.len() as u32);
            let note = Note {
                id,
                element,
                pitch: Pitch(key),
                velocity: Velocity(100),
            };
            let on_and_off = [
                (from, Event::NoteOn(note)),
                (to, Event::NoteOff { element, id }),
            ];
            self.events.extend(on_and_off.map(|(at, event)| TimedEvent {
                time: SampleTime((at * f64::from(SAMPLE_RATE)) as u64),
                event,
            }));
        }
        self
    }

    /// The same at another tempo, in thousandths of a beat per minute.
    pub(super) fn at_tempo(mut self, tempo: u32) -> Self {
        self.controls.tempo = Tempo::try_from(tempo).expect("a valid tempo");
        self
    }

    /// The same with something else that happens after some seconds.
    pub(super) fn and(mut self, at: f64, event: Event) -> Self {
        let time = SampleTime((at * f64::from(SAMPLE_RATE)) as u64);
        self.events.push(TimedEvent { time, event });
        self
    }

    /// 20 seconds in which every element plays at this level, on a beat with a stroke of the kick and
    /// a note of this bass.
    pub(super) fn of_everything(bass: InstrumentId, level: u16) -> Self {
        const LENGTH: u32 = 20;
        let controls = Scene::Pulse.controls();
        let beat = controls.tempo.samples_per_beat() / f64::from(SAMPLE_RATE);
        let held = |keys: &'static [u8]| keys.iter().map(|&key| (0.0, f64::from(LENGTH), key));
        // Notes at a distance of some beats, each of them as long as a share of it.
        let every = |beats: f64, first: f64, share: f64, keys: &'static [u8]| {
            let starts = (0..).map(move |i| (first + beats * f64::from(i)) * beat);
            let starts = starts.take_while(|&start| start < f64::from(LENGTH));
            let notes = starts.zip(keys.iter().cycle());
            notes.map(move |(start, &key)| (start, start + share * beats * beat, key))
        };
        let [kick, snare, hat] = [&[36], &[37], &[42]];
        let drums = every(1.0, 0.0, 0.5, kick)
            .chain(every(2.0, 1.0, 0.25, snare))
            .chain(every(0.5, 0.0, 0.4, hat));
        let chord = Chord::new(PitchClass::D, &[3, 7]);
        Self::new(Scene::Pulse, chord, LENGTH)
            .with(InstrumentId::Brown, level, held(&[60]))
            .with(InstrumentId::Airy, level, held(&[60]))
            .with(InstrumentId::BreathingReed, level, held(&[50, 57]))
            .with(InstrumentId::WarmAnalogue, level, held(&[50, 57, 65, 69]))
            .with(bass, level, every(1.0, 0.0, 1.0, &[38]))
            .with(
                InstrumentId::SmallGlass,
                level,
                every(4.0, 0.0, 0.25, &[81, 86]),
            )
            .with(
                InstrumentId::SoftPluck,
                level,
                every(4.0, 2.0, 0.25, &[69, 74, 77]),
            )
            .with(InstrumentId::FeltDrums, level, drums)
    }

    /// Plays all of it.
    pub(super) fn play(&self) -> Stretch {
        let mut events = self.events.clone();
        // A note ends before the next one begins.
        events.sort_by_key(|timed| (timed.time, matches!(timed.event, Event::NoteOn(_))));
        let mut events = events.into_iter().peekable();
        let mut now = Transport::start(self.controls.tempo);
        let beginning = [now.time(); 2];
        let chance = Chance::new(1);
        Score::new(
            chance,
            self.controls,
            beginning,
            Vec::new(),
            self.length,
            || {
                let bar = now;
                now = now.after_block();
                Bar {
                    now: bar,
                    controls: self.controls,
                    events: iter::from_fn(|| events.next_if(|timed| timed.time < now.time()))
                        .collect(),
                }
            },
        )
        .play()
    }
}

/// What a mixer is given for one block.
struct Bar {
    now: Transport,
    controls: Controls,
    events: Vec<TimedEvent>,
}

/// What the composer or a test wrote, for as many mixers as should play it.
struct Score {
    chance: Chance,
    controls: Controls,
    /// The time of the first bar.
    joined: SampleTime,
    /// Where the stretch starts.
    start: SampleTime,
    /// What is in force where the mixers join.
    in_force: Vec<TimedEvent>,
    bars: Vec<Bar>,
    /// The bars of the stretch.
    judged: Range<usize>,
    /// The samples of the stretch in the mix and in the output of a mixer, which are late.
    heard: [Range<usize>; 2],
}

impl Score {
    /// Writes bars from where the mixers join to the end of a stretch that lasts some seconds.
    fn new(
        chance: Chance,
        controls: Controls,
        [joined, start]: [SampleTime; 2],
        in_force: Vec<TimedEvent>,
        length: u32,
        write: impl FnMut() -> Bar,
    ) -> Self {
        let mixer = Mixer::new(chance, &controls, joined, Rate::CLOCK);
        let late = [mixer.mix_latency(), mixer.output_latency()];
        let skipped = (start - joined) as usize / BLOCK;
        let judged = skipped..skipped + seconds(length) as usize / BLOCK;
        let written = judged.end + late[1].div_ceil(BLOCK);
        Self {
            chance,
            controls,
            joined,
            start,
            in_force,
            bars: iter::repeat_with(write).take(written).collect(),
            heard: late.map(|late| judged.start * BLOCK + late..judged.end * BLOCK + late),
            judged,
        }
    }

    fn play(self) -> Stretch {
        // Every mixer computes a reverb of its own, which takes most of the time.
        let ([mix, output], parts) = thread::scope(|scope| {
            let score = &self;
            let whole = scope.spawn(|| score.whole());
            let is_on = |element: &Element| score.controls.levels[*element].is_on();
            let parts = Element::ALL.into_iter().filter(is_on);
            let parts: Vec<_> = parts
                .map(|element| scope.spawn(move || score.part(element)))
                .collect();
            let parts = parts
                .into_iter()
                .map(|part| part.join().expect("a part plays"));
            let parts: Vec<_> = parts.collect();
            (whole.join().expect("the mix plays"), parts)
        });
        let events = self.bars[self.judged.clone()].iter();
        Stretch {
            start: self.start,
            instruments: self.instruments(),
            events: events.flat_map(|bar| bar.events.iter().copied()).collect(),
            parts,
            mix,
            output,
        }
    }

    /// Gives a new mixer what is in force, or some of it.
    fn join(&self, mixer: &mut Mixer, is_own: impl Fn(&&TimedEvent) -> bool) {
        let events: Vec<_> = self.in_force.iter().filter(is_own).copied().collect();
        let first = &self.bars[0];
        mixer.join(first.now, &events, &first.controls);
    }

    /// Everything together, before and after the master.
    fn whole(&self) -> [Recording; 2] {
        let mut mixer = Mixer::new(self.chance, &self.controls, self.joined, Rate::CLOCK);
        self.join(&mut mixer, |_| true);
        let mut recordings = [const { Recording::EMPTY }; 2];
        for bar in &self.bars {
            mixer.render(bar.now, &bar.events, &bar.controls);
            recordings[0].push(mixer.mix());
            recordings[1].push(mixer.output());
        }
        let [mix, output] = recordings;
        let [in_mix, in_output] = self.heard.clone();
        [mix.samples(in_mix), output.samples(in_output)]
    }

    /// One element alone, as it is in the mix: the mixers know the levels of all elements, on which
    /// the low cut of the drone depends, but get the notes of this one only.
    fn part(&self, element: Element) -> Part {
        let mut mixer = Mixer::new(self.chance, &self.controls, self.joined, Rate::CLOCK);
        // It follows the whole mix. Here it would follow this element and hide what piles up.
        mixer.remove_glue();
        let is_note = |timed: &&TimedEvent| matches!(timed.event, Event::NoteOn(_));
        let is_own = |timed: &&TimedEvent| match timed.event {
            Event::NoteOn(note) => note.element == element,
            _ => true,
        };
        self.join(&mut mixer, is_own);
        let half = || Mixer::without_shared_effects(self.chance, &self.controls, self.joined);
        let holds = matches!(element, Element::Bass | Element::Drone | Element::Pads);
        let mut halves = holds.then(|| {
            let mut halves = vec![half(), half()];
            self.join(&mut halves[0], is_own);
            self.join(&mut halves[1], |timed| !is_note(timed));
            halves
        });
        let mut recordings = [const { Recording::EMPTY }; 5];
        let mut onsets = 0;
        let mut latest = self.joined;
        for bar in &self.bars {
            let events: Vec<_> = bar.events.iter().filter(is_own).copied().collect();
            mixer.render(bar.now, &events, &bar.controls);
            recordings[0].push(mixer.stem(BusId::Element(element)));
            recordings[1].push(mixer.mix());
            let mut echoed = mixer.mix().clone();
            echoed.add(mixer.stem(BusId::Reverb), Gain::constant(-1.0));
            recordings[2].push(&echoed);
            let Some(halves) = &mut halves else { continue };
            let mut split = [const { Vec::new() }; 2];
            for timed in events {
                if is_note(&&timed) {
                    // The notes of a chord start together and stay together.
                    if timed.time > latest {
                        latest = timed.time;
                        onsets += 1;
                    }
                    split[onsets % 2].push(timed);
                } else {
                    for events in &mut split {
                        events.push(timed);
                    }
                }
            }
            let halves = halves.iter_mut().zip(&split).zip(&mut recordings[3..]);
            for ((half, events), recording) in halves {
                half.render(bar.now, events, &bar.controls);
                recording.push(half.stem(BusId::Element(element)));
            }
        }
        let [dry, wet, echoed, one, other] = recordings;
        let cut = |recording: Recording| recording.samples(self.heard[0].clone());
        Part {
            element,
            dry: cut(dry),
            heard: cut(wet),
            echoed: cut(echoed),
            halves: holds.then(|| [one, other].map(cut)),
        }
    }

    /// The instruments of all elements and when they got them.
    fn instruments(&self) -> Vec<(SampleTime, Element, InstrumentId)> {
        let written = self.bars.iter().flat_map(|bar| &bar.events);
        let events = self.in_force.iter().chain(written);
        let instruments = events.filter_map(|timed| match timed.event {
            Event::Instrument {
                element,
                instrument,
                ..
            } => Some((timed.time, element, instrument)),
            _ => None,
        });
        instruments.collect()
    }
}

/// A stretch of music as it was played.
pub(super) struct Stretch {
    pub(super) start: SampleTime,
    /// Everything that happened in it.
    pub(super) events: Vec<TimedEvent>,
    /// The instruments of all elements and when they got them, from before the start.
    instruments: Vec<(SampleTime, Element, InstrumentId)>,
    /// The elements that are switched on.
    pub(super) parts: Vec<Part>,
    /// All of them together before the master.
    pub(super) mix: Recording,
    /// What comes out in the end.
    pub(super) output: Recording,
}

/// One element alone.
pub(super) struct Part {
    pub(super) element: Element,
    /// Without its echoes and its reverb.
    pub(super) dry: Recording,
    /// With them.
    pub(super) heard: Recording,
    /// With its echoes and without its reverb.
    pub(super) echoed: Recording,
    /// Without them, and with only every second chord or note in each, for an element that holds
    /// its notes.
    pub(super) halves: Option<[Recording; 2]>,
}

impl Stretch {
    /// A stretch in which only this part is heard and no event is known.
    pub(super) fn of(part: Part, mix: Recording, output: Recording) -> Self {
        Self {
            start: SampleTime(0),
            events: Vec::new(),
            instruments: Vec::new(),
            parts: vec![part],
            mix,
            output,
        }
    }

    /// The instrument that an element has some seconds after the start.
    pub(super) fn instrument(&self, element: Element, seconds: f64) -> Option<InstrumentId> {
        let time = self.start + (seconds * f64::from(SAMPLE_RATE)) as u64;
        let theirs = self.instruments.iter().rev();
        let mut theirs = theirs.filter(|&&(since, of, _)| of == element && since <= time);
        theirs.next().map(|&(_, _, instrument)| instrument)
    }

    /// Whether a note of an element begins or ends around some seconds after the start.
    pub(super) fn has_change(&self, element: Element, seconds: f64) -> bool {
        self.events.iter().any(|timed| {
            let is_change = match timed.event {
                Event::NoteOn(note) => note.element == element,
                Event::NoteOff { element: of, .. } => of == element,
                Event::Harmony(plan) => self.lifts_pedal(element, timed.time, plan.chord),
                _ => false,
            };
            is_change && (-0.4..0.2).contains(&(self.seconds_to(timed.time) - seconds))
        })
    }

    /// Whether an element is a piano with a note from before some time that is not in a chord. Its
    /// dampers end such a note when the chord begins.
    fn lifts_pedal(&self, element: Element, time: SampleTime, chord: Chord) -> bool {
        let leaves = |timed: &TimedEvent| {
            matches!(timed.event, Event::NoteOn(note) if note.element == element
                && !chord.tones.contains(note.pitch.class()))
        };
        let instrument = self.instrument(element, self.seconds_to(time));
        let pianos = [InstrumentId::FeltUpright, InstrumentId::GrandPiano];
        let mut before = self.events.iter().filter(|timed| timed.time < time);
        instrument.is_some_and(|id| pianos.contains(&id)) && before.any(leaves)
    }

    /// The seconds at which an element starts notes, and the lowest of those that start together.
    pub(super) fn onsets(&self, element: Element) -> Vec<(f64, Pitch)> {
        let mut onsets: Vec<(f64, Pitch)> = Vec::new();
        for timed in &self.events {
            let Event::NoteOn(note) = timed.event else {
                continue;
            };
            if note.element != element {
                continue;
            }
            let at = self.seconds_to(timed.time);
            match onsets.last_mut() {
                Some((last, lowest)) if *last >= at => *lowest = note.pitch.min(*lowest),
                _ => onsets.push((at, note.pitch)),
            }
        }
        onsets
    }

    /// Seconds from the start of the stretch to an event.
    pub(super) fn seconds_to(&self, time: SampleTime) -> f64 {
        (time - self.start) as f64 / f64::from(SAMPLE_RATE)
    }
}

impl Display for Scenario {
    /// Writes how to hear it with the command-line program.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self {
            seed,
            scene,
            changes,
            start,
            length,
        } = self;
        let scene = scene.name().to_lowercase();
        write!(
            f,
            "soundscape render --scene {scene} --seed {seed} --start {start} --length {length}"
        )?;
        if !changes.is_empty() {
            let entry = |set| serde_json::json!({ "at": "0", "set": set });
            let changes: Vec<_> = changes.iter().map(entry).collect();
            let changes = serde_json::to_string(&changes).expect("changes can be written");
            write!(f, " --changes <(echo '{changes}')")?;
        }
        Ok(())
    }
}

/// A level or another control, in thousandths.
pub(super) fn amount(thousandths: u16) -> Amount {
    Amount::try_from(thousandths).expect("a valid amount")
}
