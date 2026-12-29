//! Pieces of music, written by the real composer and played by the engine or the graph.

use std::{
    fmt::{self, Display, Formatter},
    iter,
    ops::Range,
    thread,
};

use soundscape_engine::{
    Composition, Transport, WrittenBlock,
    audio::{BLOCK, Rate, SAMPLE_RATE},
    chance::Chance,
    element::Element,
    event::{Event, Note, NoteId, TimedEvent, Velocity},
    harmony::{Chord, HarmonicPlan, Pitch, PitchClass},
    instruments::InstrumentId,
    mixer::{BusId, Mixer},
    scenes::{Amount, ControlChange, Controls, LevelRange, Scene},
    test_sound::Recording,
    time::{SampleTime, Tempo, seconds},
};

use crate::{
    arrangement::Arrangement,
    clock::Clock,
    graph::{self, Tap},
    player::Player,
    stage::quality,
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
    pub(super) fn play(&self, by: By) -> Stretch {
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
        .play(by)
    }
}

/// A note that a test gives: the seconds at which it begins and ends, and its key.
pub(super) type GivenNote = (f64, f64, u8);

/// Notes that a test gives, played like written ones, for a fault that needs certain ones. The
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
    pub(super) fn play(&self, by: By) -> Stretch {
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
        .play(by)
    }
}

/// Who plays the music.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    Engine,
    Graph,
}

impl By {
    pub(super) const ALL: [Self; 2] = [Self::Engine, Self::Graph];
}

impl Display for By {
    /// Writes it as the command-line program calls it.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Engine => "engine",
            Self::Graph => "graph",
        })
    }
}

/// Where somebody listens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// An element without its echoes and its reverb.
    Dry(Element),
    Reverb,
    /// All of them before the glue, which follows the whole mix. For one element, it would follow
    /// that and hide what piles up.
    Unglued,
    Mix,
    Output,
}

/// What is played in one block.
#[derive(Debug, Clone)]
struct Bar {
    now: Transport,
    controls: Controls,
    events: Vec<TimedEvent>,
}

/// What the composer or a test wrote, or a part of it.
#[derive(Debug, Clone)]
struct Score {
    chance: Chance,
    controls: Controls,
    /// The time of the first bar.
    joined: SampleTime,
    /// Where the stretch starts.
    start: SampleTime,
    /// What is in force at the first bar.
    in_force: Vec<TimedEvent>,
    bars: Vec<Bar>,
    /// The bars of the stretch.
    judged: Range<usize>,
}

impl Score {
    /// Bars after the stretch, because the sound is late and the graph has to know what comes.
    const MORE: usize = 32;

    /// Writes bars from the first one to the end of a stretch that lasts some seconds.
    fn new(
        chance: Chance,
        controls: Controls,
        [joined, start]: [SampleTime; 2],
        in_force: Vec<TimedEvent>,
        length: u32,
        write: impl FnMut() -> Bar,
    ) -> Self {
        let skipped = (start - joined) as usize / BLOCK;
        let judged = skipped..skipped + seconds(length) as usize / BLOCK;
        let written = judged.end + Self::MORE;
        Self {
            chance,
            controls,
            joined,
            start,
            in_force,
            bars: iter::repeat_with(write).take(written).collect(),
            judged,
        }
    }

    fn play(self, by: By) -> Stretch {
        // A reverb of its own for every element takes most of the time.
        let ([mix, output], parts) = thread::scope(|scope| {
            let score = &self;
            let whole = scope.spawn(move || score.heard(by, [Place::Mix, Place::Output]));
            let is_on = |element: &Element| score.controls.levels[*element].is_on();
            let parts = Element::ALL.into_iter().filter(is_on);
            let parts: Vec<_> = parts
                .map(|element| scope.spawn(move || score.part(by, element)))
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

    /// The same with only some of its events, which are asked for in order.
    fn only(&self, mut is_kept: impl FnMut(&TimedEvent) -> bool) -> Self {
        let mut score = self.clone();
        score.in_force.retain(&mut is_kept);
        for bar in &mut score.bars {
            bar.events.retain(&mut is_kept);
        }
        score
    }

    /// One element alone, as it is in the mix: the levels of all elements are known, on which the
    /// low cut of the drone depends, but there are only the notes of this one.
    fn part(&self, by: By, element: Element) -> Part {
        let own = self.only(|timed| match timed.event {
            Event::NoteOn(note) => note.element == element,
            _ => true,
        });
        let places = [Place::Dry(element), Place::Unglued, Place::Reverb];
        let [dry, heard, reverb] = own.heard(by, places);
        let mut echoed = heard.clone();
        for (sum, reverb) in [
            (&mut echoed.left, reverb.left),
            (&mut echoed.right, reverb.right),
        ] {
            for (sum, reverb) in sum.iter_mut().zip(reverb) {
                *sum -= reverb;
            }
        }
        let holds = matches!(element, Element::Bass | Element::Drone | Element::Pads);
        let halves = holds.then(|| {
            [0, 1].map(|half| {
                let mut onsets = 0;
                let mut latest = self.joined;
                let every_second = own.only(|timed| {
                    if !matches!(timed.event, Event::NoteOn(_)) {
                        return true;
                    }
                    // The notes of a chord start together and stay together.
                    if timed.time > latest {
                        latest = timed.time;
                        onsets += 1;
                    }
                    onsets % 2 == half
                });
                let [half] = every_second.heard(by, [Place::Dry(element)]);
                half
            })
        });
        Part {
            element,
            dry,
            heard,
            echoed,
            halves,
        }
    }

    /// What is heard of the stretch at these places.
    fn heard<const COUNT: usize>(&self, by: By, places: [Place; COUNT]) -> [Recording; COUNT] {
        match by {
            By::Engine => self.heard_from_the_engine(places),
            By::Graph => self.heard_from_the_graph(places),
        }
    }

    fn heard_from_the_engine<const COUNT: usize>(
        &self,
        places: [Place; COUNT],
    ) -> [Recording; COUNT] {
        let (chance, controls) = (self.chance, &self.controls);
        let is_dry = places.iter().all(|place| matches!(place, Place::Dry(_)));
        let mut mixer = if is_dry {
            Mixer::without_shared_effects(chance, controls, self.joined)
        } else {
            Mixer::new(chance, controls, self.joined, Rate::CLOCK)
        };
        if places.contains(&Place::Unglued) {
            mixer.remove_glue();
        }
        let first = &self.bars[0];
        mixer.join(first.now, &self.in_force, &first.controls);
        let mut recordings = places.map(|_| Recording::default());
        for bar in &self.bars {
            mixer.render(bar.now, &bar.events, &bar.controls);
            for (recording, place) in recordings.iter_mut().zip(places) {
                recording.push(match place {
                    Place::Dry(element) => mixer.stem(BusId::Element(element)),
                    Place::Reverb => mixer.stem(BusId::Reverb),
                    Place::Unglued | Place::Mix => mixer.mix(),
                    Place::Output => mixer.output(),
                });
            }
        }
        let late = places.map(|place| match place {
            Place::Output => mixer.output_latency(),
            _ => mixer.mix_latency(),
        });
        self.judged(recordings, late)
    }

    fn heard_from_the_graph<const COUNT: usize>(
        &self,
        places: [Place; COUNT],
    ) -> [Recording; COUNT] {
        let taps = places.map(|place| match place {
            Place::Dry(element) => Tap::Bus(BusId::Element(element)),
            Place::Reverb => Tap::Bus(BusId::Reverb),
            Place::Unglued => Tap::Unglued,
            Place::Mix => Tap::Mix,
            Place::Output => Tap::Out,
        });
        let clock = Clock::new(self.joined, Rate::CLOCK);
        let first = &self.bars[0];
        let mut arrangement = Arrangement::new(
            clock,
            first.now,
            self.chance,
            &first.controls,
            &self.in_force,
        );
        let mut bars = self.bars.iter().map(|bar| WrittenBlock {
            start: bar.now,
            controls: bar.controls,
            events: &bar.events,
        });
        // The rate is that of the clock, so a block is a step.
        arrangement.follow(&bars.next().expect("some bars"));
        let mut player = Player::new(
            arrangement,
            clock,
            self.chance,
            &taps,
            graph::types,
            quality(clock.rate()),
        );
        let mut recordings = places.map(|_| Recording::default());
        for (bar, next) in self.bars.iter().zip(bars) {
            let ahead = next.start.time();
            player.follow(&next);
            assert!(player.knows_enough(ahead + BLOCK as u64, ahead));
            player.render(bar.now.time(), ahead);
            for (recording, tap) in recordings.iter_mut().zip(taps) {
                recording.push(player.heard_at(tap.sink()));
            }
        }
        assert_eq!(player.take_faults(), [""; 0]);
        self.judged(recordings, [player.latency(); COUNT])
    }

    /// The stretch in recordings from the first bar on, which are late by so many samples.
    fn judged<const COUNT: usize>(
        &self,
        recordings: [Recording; COUNT],
        late: [usize; COUNT],
    ) -> [Recording; COUNT] {
        let mut late = late.into_iter();
        recordings.map(|recording| {
            let late = late.next().expect("one for each recording");
            let Range { start, end } = self.judged;
            recording.samples(start * BLOCK + late..end * BLOCK + late)
        })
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
