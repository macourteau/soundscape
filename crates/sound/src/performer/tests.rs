use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use soundscape_engine::{
    audio::{BLOCK, Gain, SAMPLE_RATE},
    echo::{LongEcho, ShortEcho},
    element::{Element, PerElement},
    event::{Event, Note},
    instruments::{InstrumentId, InstrumentSet},
    mixer::{Smooth, room},
    scenes::{Amount, ControlChange, Controls, LevelRange, Scene},
    test_sound::each,
    time::Tempo,
};

use tonemill::{
    NoteAction,
    node::{Activity, AudioOutput, Node, Place, Start, Stretch},
};

use super::*;
use crate::{
    arrangement,
    direct::{Direct, difference, own},
    own::{self, GIVES_WAY},
    player::MOST_FAULTS,
    stage::{Role, doubles, quality},
};

/// Blocks in a second.
const SECOND: usize = SAMPLE_RATE as usize / BLOCK;

/// The rates at which a control step is as long as a block, a little longer, and six blocks long.
const RATES: [u32; 3] = [48_000, 44_100, 8_000];

fn rate(hertz: u32) -> Rate {
    Rate::new(hertz).expect("a rate in the range")
}

fn amount(thousandths: u16) -> Amount {
    Amount::try_from(thousandths).expect("a valid amount")
}

/// All instruments of an element.
fn every(element: Element) -> impl Iterator<Item = InstrumentId> {
    InstrumentSet::all_for(element).iter()
}

/// The start of a second.
fn second(number: u64) -> SampleTime {
    SampleTime(number * u64::from(SAMPLE_RATE))
}

/// The elements that have a choice of instruments.
fn changing() -> impl Iterator<Item = Element> {
    let has_choice = |&element: &Element| every(element).count() > 1;
    Element::ALL.into_iter().filter(has_choice)
}

/// The changes of a listener who is never content. They go round.
fn changes(number: usize) -> Vec<Change> {
    let count = changing().count();
    let round = number / (count + 3);
    let there = round.is_multiple_of(2);
    match number % (count + 3) {
        0 => {
            let tempo = if there { Tempo::MAX } else { Tempo::MIN };
            vec![ControlChange::Tempo(tempo).into()]
        }
        1 => {
            let brightness = amount(if there { 900 } else { 100 });
            vec![ControlChange::Brightness(brightness).into()]
        }
        // Another scene, with other instruments.
        2 => {
            let to = Scene::ALL[round % Scene::ALL.len()].controls();
            let levels = to.levels.iter();
            let levels = levels.map(|(element, &range)| ControlChange::Level { element, range });
            let allowed = to.instruments.iter();
            let allowed =
                allowed.map(|(element, &allowed)| ControlChange::Instruments { element, allowed });
            let others = [
                ControlChange::Tempo(to.tempo),
                ControlChange::Eventfulness(amount(1000)),
                ControlChange::Temperature(amount(1000)),
                ControlChange::Pulse(to.pulse),
                ControlChange::BassStyle(to.bass_style),
            ];
            let changes = levels.chain(allowed).chain(others);
            changes.map(Change::Glide).collect()
        }
        index => {
            let element = changing().nth(index - 3).expect("one of them");
            let next = every(element).nth(round % every(element).count());
            let allowed = next.into_iter().collect();
            vec![ControlChange::Instruments { element, allowed }.into()]
        }
    }
}

/// What happened while somebody listened.
#[derive(Debug, Default)]
struct Seen {
    notes: usize,
    /// Changes of instrument that take a while, and others.
    gradual: usize,
    sudden: usize,
    echoes: usize,
    phrases: usize,
}

/// The start or the end of a note, as a node heard it.
#[derive(Debug, Clone, Copy)]
struct Heard {
    /// The node has this place among all that were made.
    node: usize,
    /// What the node was at the end of the control step, if it is an own one.
    instrument: Option<InstrumentId>,
    sample: u64,
    action: NoteAction,
}

/// Takes the place of an instrument and makes no sound, so that hours take no time. It writes down
/// its notes, if they are those of the composer.
struct Listens {
    node: usize,
    role: Role,
    instrument: Option<InstrumentId>,
    into: Option<Place<u32>>,
    output: Place<AudioOutput>,
    heard: Arc<Mutex<Vec<Heard>>>,
    /// Gives something that is no sound instead.
    is_broken: bool,
}

impl Node<f32> for Listens {
    fn begin_step(&mut self, controls: &tonemill::node::Controls<'_, f32>) {
        let into = self.into.map(|into| controls.parameter(into).now as usize);
        self.instrument = into.map(|into| InstrumentId::ALL[into]);
    }

    fn compute(&mut self, stretch: &mut Stretch<'_, f32>) {
        let notes = stretch.notes().iter();
        let notes = notes.filter(|event| {
            let is_chord = matches!(event.action, NoteAction::Chord { .. });
            !is_chord && !matches!(self.role, Role::Noise(_))
        });
        let mut heard = self.heard.lock().expect("no other test uses it");
        heard.extend(notes.map(|event| Heard {
            node: self.node,
            instrument: self.instrument,
            sample: event.sample,
            action: event.action,
        }));
        if self.is_broken {
            let mut output = stretch.output(self.output);
            output
                .channels_mut()
                .for_each(|channel| channel.fill(f32::NAN));
        }
    }

    fn end_step(&mut self) -> Activity {
        if self.is_broken {
            Activity::Sounding
        } else {
            Activity::Resting
        }
    }
}

/// Minutes in which the listener changes something every few seconds, and then leaves the music
/// alone.
const RESTLESS: usize = 8;

/// A performer whose instruments are silent, and what they hear.
fn silent(music: Composition, hertz: u32, is_broken: bool) -> (Performer, Arc<Mutex<Vec<Heard>>>) {
    let heard = Arc::default();
    let types = |own| {
        let (heard, nodes) = (Arc::clone(&heard), AtomicUsize::new(0));
        let nodes = Arc::new(nodes);
        doubles(own, move |role, start: &Start<'_>| {
            Ok(Listens {
                node: nodes.fetch_add(1, Ordering::Relaxed),
                instrument: None,
                into: match role {
                    Role::Own(_) => Some(start.place(own::INTO)?),
                    _ => None,
                },
                role,
                output: start.place(own::OUT)?,
                heard: Arc::clone(&heard),
                is_broken,
            })
        })
    };
    (
        Performer::with_types(music, rate(hertz), &[], types, quality(rate(hertz)), |_| {}),
        heard,
    )
}

/// Plays for some minutes, and checks that the performer keeps its lead. Returns all events.
fn listen(performer: &mut Performer, minutes: usize) -> Vec<TimedEvent> {
    let what = format!("{:?}", performer.clock);
    let mut events = Vec::new();
    for second in 0..minutes * 60 {
        if second / 60 % (2 * RESTLESS) < RESTLESS && second % 7 == 3 {
            for change in changes(second / 7) {
                performer.apply(change).expect("a valid change");
            }
        }
        for _ in 0..SECOND {
            performer.render();
            events.extend_from_slice(performer.events());
        }
        assert_eq!(performer.take_faults(), [""; 0], "{what}, second {second}");
    }
    events
}

impl Seen {
    fn of(events: &[TimedEvent]) -> Self {
        let mut seen = Self::default();
        for timed in events {
            match timed.event {
                Event::NoteOn(_) => seen.notes += 1,
                Event::Instrument { gradual: true, .. } => seen.gradual += 1,
                Event::Instrument { .. } => seen.sudden += 1,
                Event::ShortEcho(_) => seen.echoes += 1,
                Event::LongEcho(LongEcho::Opens { .. }) => seen.phrases += 1,
                _ => {}
            }
        }
        seen
    }
}

/// Checks that each note began once, on its sample, in the instrument that played then, and ended
/// there as well, unless that had faded out.
fn assert_heard(events: &[TimedEvent], heard: &[Heard], clock: Clock) {
    let (mut starts, mut ends) = (HashMap::new(), HashMap::new());
    for note in heard {
        let is_first = match note.action {
            NoteAction::Start { id, .. } => starts.insert(id.0, *note).is_none(),
            NoteAction::End { id, velocity } if velocity != GIVES_WAY => {
                ends.insert(id.0, *note).is_none()
            }
            _ => true,
        };
        assert!(is_first, "{clock:?}: twice {note:?}");
    }

    let mut played = 0;
    let mut current = PerElement::from_fn(|_| None);
    // The changes of instrument, without those in which one turns into another.
    let mut handed_over = PerElement::from_fn(|_| Vec::new());
    let mut began = HashMap::new();
    for (index, timed) in events.iter().enumerate() {
        let sample = clock.sample(timed.time);
        match timed.event {
            Event::Instrument {
                element,
                instrument,
                gradual,
            } => {
                current[element] = Some(instrument);
                if !gradual {
                    handed_over[element].push(timed.time);
                }
            }
            // Noise has no notes, and tuned noise plays those of the chord.
            Event::NoteOn(Note { element, .. }) | Event::NoteOff { element, .. }
                if matches!(element, Element::Noise | Element::TunedNoise) => {}
            Event::NoteOn(note) => {
                let start = starts.get(&u64::from(note.id.0));
                let start = start.unwrap_or_else(|| panic!("{clock:?}: nobody hears {note:?}"));
                assert_eq!(start.sample, sample, "{clock:?}: {note:?}");
                let expected = arrangement::start(note);
                let pitch = |action| match action {
                    NoteAction::Start { pitch, .. } => Some(pitch),
                    _ => None,
                };
                assert_eq!(pitch(start.action), pitch(expected), "{clock:?}");
                // Nodes of Tonemill need another velocity.
                if start.instrument.is_some() {
                    assert_eq!(start.action, expected, "{clock:?}");
                }
                // A node knows what it is at the end of the step, and may begin to turn before.
                let end = (sample + 1).next_multiple_of(STEP as u64);
                let later = events[index..].iter();
                let turns = later
                    .take_while(|timed| clock.sample(timed.time) < end)
                    .any(|timed| match timed.event {
                        Event::Instrument {
                            element,
                            instrument,
                            gradual: true,
                        } => element == note.element && start.instrument == Some(instrument),
                        _ => false,
                    });
                let is_right = turns
                    || start.instrument.is_none()
                    || current[note.element] == start.instrument;
                assert!(is_right, "{clock:?}: {note:?} in {start:?}");
                began.insert(note.id, (timed.time, start.node));
                played += 1;
            }
            Event::NoteOff { element, id } => {
                let (start, node) = began[&id];
                let Some(end) = ends.get(&u64::from(id.0)) else {
                    // The second instrument after it lets it fade out, in half a second.
                    let later = handed_over[element].iter().filter(|&&time| time >= start);
                    let fades = later.copied().nth(1);
                    let is_gone = fades.is_some_and(|time| time + second(1).0 / 2 <= timed.time);
                    assert!(is_gone, "{clock:?}: {id:?} never ends");
                    continue;
                };
                assert_eq!((end.sample, end.node), (sample, node), "{clock:?}: {id:?}");
            }
            _ => {}
        }
    }
    assert_eq!(starts.len(), played, "{clock:?}");
}

/// Plays an hour. Everything that the music does happens on its sample, and nothing else does.
fn check_an_hour(hertz: u32, scene: Scene) {
    let music = Composition::new(scene as u32 + 1, scene.controls());
    let (mut performer, heard) = silent(music, hertz, false);
    let events = listen(&mut performer, 60);
    let seen = Seen::of(&events);
    assert!(
        seen.notes > 1000 && seen.gradual > 0 && seen.sudden > 100,
        "{scene:?} at {hertz} Hz: {seen:?}"
    );
    assert!(
        seen.echoes > 5 && seen.phrases > 10,
        "{scene:?} at {hertz} Hz: {seen:?}"
    );
    // The sample of the last tick can be one that was not computed.
    let rendered = performer.clock.sample(performer.time());
    let is_rendered = |timed: &TimedEvent| performer.clock.sample(timed.time) < rendered;
    let count = events.partition_point(is_rendered);
    // The core computes whole steps, and so a little more.
    let heard = heard.lock().expect("nobody else uses it");
    let heard: Vec<_> = heard
        .iter()
        .filter(|note| note.sample < rendered)
        .copied()
        .collect();
    assert_heard(&events[..count], &heard, performer.clock);
}

#[test]
fn nothing_is_late_or_refused_in_an_hour() {
    let scenes = [Scene::Everyday, Scene::Deep, Scene::Pulse];
    each(RATES.into_iter().zip(scenes), |(hertz, scene)| {
        check_an_hour(hertz, scene);
    });
}

#[test]
#[ignore = "computes 18 hours of music, for when the arrangement changes"]
fn nothing_is_late_or_refused_in_an_hour_of_every_scene_at_every_rate() {
    let cases = RATES.map(|hertz| Scene::ALL.map(|scene| (hertz, scene)));
    each(cases.concat(), |(hertz, scene)| check_an_hour(hertz, scene));
}

#[test]
fn sound_that_is_none_is_told_as_a_fault() {
    let music = Composition::new(1, Scene::Everyday.controls());
    let (mut performer, _) = silent(music, 48_000, true);
    for _ in 0..SECOND {
        performer.render();
    }
    let faults = performer.take_faults();
    assert!((1..=MOST_FAULTS).contains(&faults.len()), "{faults:?}");
    assert!(faults[0].contains("NotANumber"), "{faults:?}");
    assert_eq!(performer.output().peak().to_bits(), 0.0_f32.to_bits());
}

#[test]
fn instruments_come_and_go_without_faults() {
    for hertz in RATES {
        let music = Composition::new(9, Scene::Pulse.controls());
        let events = listen(
            &mut Performer::resume(music, rate(hertz), Quality::File, |_| {}),
            3,
        );
        let seen = Seen::of(&events);
        assert!(seen.notes > 50 && seen.sudden > 20, "{hertz} Hz: {seen:?}");
    }
}

/// The first instrument of an element that is Soundscape's own, if it has one.
fn first_own(element: Element) -> Option<InstrumentId> {
    own().find(|id| id.definition().element == element)
}

/// Every element with one instrument, so that none changes. It is an own one if there is any.
fn unchanging() -> Controls {
    let mut controls = Scene::Pulse.controls();
    for element in Element::ALL {
        let id = first_own(element).or_else(|| every(element).next());
        controls.instruments[element] = id.into_iter().collect();
    }
    controls
}

/// Goes on with music from where it is, once with a performer and once without a graph, and returns
/// how far the sounds of the tracks with own instruments are apart in each second in which they play.
/// The first one is left out, as the output of a core fades in.
fn differences(music: &Composition, hertz: u32, seconds: usize) -> Vec<f64> {
    let elements = Element::ALL.into_iter();
    let elements = elements.filter(|&element| first_own(element).is_some());
    let taps: Vec<_> = elements.map(Tap::Tracks).collect();
    let mut performer = Performer::with_types(
        music.clone(),
        rate(hertz),
        &taps,
        graph::types,
        quality(rate(hertz)),
        |_| {},
    );
    let mut without = Without::resume(music.clone(), rate(hertz));
    let heard = |blocks: usize, render: &mut dyn FnMut() -> StereoBlock| {
        let mut heard = [Vec::new(), Vec::new()];
        for _ in 0..blocks {
            let block = render();
            heard[0].extend_from_slice(&block.left);
            heard[1].extend_from_slice(&block.right);
        }
        heard
    };
    let late = performer.latency();
    // Another second has room for what is late.
    let mut sound = heard((seconds + 1) * SECOND, &mut || {
        let mut sum = StereoBlock::SILENCE;
        sum.silence(performer.render().left.len());
        let tracks = taps.iter().map(|&tap| performer.heard_at(tap));
        tracks.for_each(|track| sum.add(track, Gain::constant(1.0)));
        sum
    });
    assert_eq!(performer.take_faults(), [""; 0]);
    for side in &mut sound {
        side.drain(..late);
    }
    let expected = heard(seconds * SECOND, &mut || without.render());
    let each = (1..seconds).filter_map(|second| {
        let part = |sound: &[Vec<f32>; 2]| {
            let [start, end] = [second, second + 1].map(|second| second * hertz as usize);
            sound.each_ref().map(|side| side[start..end].to_vec())
        };
        let expected = part(&expected);
        let plays = expected.iter().flatten().any(|sample| sample.abs() > 0.003);
        plays.then(|| difference(&part(&sound), &expected))
    });
    let each: Vec<_> = each.collect();
    assert!(each.len() > seconds / 2, "{} seconds of sound", each.len());
    each
}

/// Plays music in which every element has one instrument, which may turn into another one. Only own
/// instruments are heard.
struct Without {
    music: Composition,
    clock: Clock,
    instruments: Vec<Direct>,
    brightness: Smooth,
    /// The echo that notes are tuned to, and the one to come with its time.
    echo: ShortEcho,
    next_echo: Option<(ShortEcho, SampleTime)>,
    /// What was in force at the start, or happens on a sample of the next block.
    waiting: Vec<TimedEvent>,
}

impl Without {
    fn resume(music: Composition, rate: Rate) -> Self {
        let now = music.time();
        let brightness = music.steering().current(now).brightness.fraction();
        let joining = music.playing().without_short_notes().events(now);
        let echo = joining.iter().find_map(|timed| match timed.event {
            Event::ShortEcho(echo) => Some(echo),
            _ => None,
        });
        Self {
            clock: Clock::new(now, rate),
            instruments: Vec::new(),
            brightness: Smooth::new(brightness),
            echo: echo.unwrap_or_default(),
            next_echo: None,
            waiting: joining,
            music,
        }
    }

    fn render(&mut self) -> StereoBlock {
        let (clock, chance) = (self.clock, self.music.chance());
        let block = self.music.write();
        let brightness = self
            .brightness
            .towards(block.controls.brightness.fraction());
        let now = block.start.time();
        for timed in block.events {
            if let Event::ShortEcho(echo) = timed.event {
                self.next_echo = Some((echo, timed.time + second(5).0));
            }
        }
        if let Some((echo, _)) = self.next_echo.take_if(|(_, time)| *time <= now) {
            self.echo = echo;
        }
        let mut events = std::mem::take(&mut self.waiting);
        events.extend(block.events);
        for timed in &mut events {
            match timed.event {
                Event::Instrument { gradual: true, .. } => {}
                Event::Instrument { instrument, .. } => {
                    if own().any(|id| id == instrument) {
                        self.instruments
                            .push(Direct::new(instrument, clock, chance));
                    }
                }
                // A node knows only the tick that is nearest to the sample.
                _ => {
                    let sample = clock.sample(timed.time.max(now));
                    timed.time = clock.tick(sample);
                }
            }
        }
        // The nearest tick can be the first one of the next block.
        let end = now + BLOCK as u64;
        self.waiting = events.extract_if(.., |timed| timed.time >= end).collect();
        let mut sum = StereoBlock::SILENCE;
        sum.silence(clock.rate().block(now));
        for direct in &mut self.instruments {
            direct.music.short_echo = self.echo;
            let sound = direct.block(block.start, &events, brightness.to);
            sum.add(&sound, Gain::constant(1.0));
        }
        sum
    }
}

#[test]
fn music_sounds_as_it_does_without_a_graph() {
    let mut music = Composition::new(3, unchanging());
    for start in [0, 300] {
        music.advance(second(start), &mut Vec::new());
        for hertz in RATES {
            let apart = differences(&music, hertz, 30);
            let is_same = apart.iter().all(|&apart| apart < -90.0);
            assert!(is_same, "from second {start} at {hertz} Hz: {apart:.0?} dB");
        }
    }
}

/// At other rates, a control step gets one brightness and a block another.
#[test]
fn instruments_follow_brightness_and_tempo_as_they_do_without_a_graph() {
    let mut music = Composition::new(3, unchanging());
    music.advance(second(300), &mut Vec::new());
    // A scene change takes 25 seconds.
    let brighter = ControlChange::Brightness(amount(1000));
    for change in [brighter, ControlChange::Tempo(Tempo::MAX)] {
        music.apply(Change::Glide(change)).expect("a valid change");
    }
    let apart = differences(&music, 48_000, 30);
    let is_same = apart.iter().all(|&apart| apart < -90.0);
    assert!(is_same, "{apart:.0?} dB");
}

#[test]
fn instruments_that_turn_into_others_go_on_from_where_they_are() {
    for element in [Element::Bells, Element::Leads] {
        let mut controls = unchanging();
        controls.temperature = amount(1000);
        let id = first_own(element).expect("the element has one");
        let into = own().find(|&other| other != id && id.resembles(other));
        controls.instruments[element] = [Some(id), into].into_iter().flatten().collect();

        let mut music = Composition::new(3, controls);
        let mut events = Vec::new();
        let is_turn =
            |timed: &TimedEvent| matches!(timed.event, Event::Instrument { gradual: true, .. });
        while !events.iter().any(is_turn) {
            events.clear();
            let later = music.time() + u64::from(SAMPLE_RATE);
            music.advance(later, &mut events);
        }
        for later in [0, 60, 80] {
            music.advance(music.time() + second(later).0, &mut Vec::new());
            let apart = differences(&music, 48_000, 20);
            let is_close = apart.iter().all(|&apart| apart < -40.0);
            assert!(
                is_close,
                "{element:?}, {later} seconds later: {apart:.0?} dB"
            );
        }
    }
}

#[test]
fn events_are_those_of_the_music_block_by_block() {
    for hertz in RATES {
        let mut music = Composition::new(4, Scene::Pulse.controls());
        music.advance(second(200), &mut Vec::new());
        // One change takes effect in the first block, and one while the performer plays.
        let start = music.time();
        let changes = [
            (start, Tempo::MAX),
            (start + 30 * u64::from(SAMPLE_RATE), Tempo::MIN),
        ];
        let direct = |music: &mut Composition| {
            for (time, tempo) in changes {
                if time == music.time() {
                    let applied = music.apply(ControlChange::Tempo(tempo));
                    applied.expect("a valid change");
                }
            }
        };
        let mut performer = Performer::resume(music.clone(), rate(hertz), Quality::File, direct);
        for _ in 0..60 * SECOND {
            assert_eq!(performer.time(), music.time());
            performer.render_with(direct);
            direct(&mut music);
            assert_eq!(performer.events(), music.write().events);
        }
    }
}

fn power(block: &StereoBlock) -> f64 {
    let samples = block.left.iter().chain(block.right.iter());
    samples.map(|&sample| f64::from(sample).powi(2)).sum()
}

/// A performer in the quality of files whose music somebody hears at these places.
fn listened_to(music: Composition, hertz: u32, taps: &[Tap]) -> Performer {
    let profile = Quality::File.profile();
    Performer::with_types(music, rate(hertz), taps, graph::types, profile, |_| {})
}

#[test]
fn stems_add_up_to_what_goes_into_the_glue() {
    for hertz in RATES {
        let taps: Vec<_> = Tap::stems().map(Tap::Bus).chain([Tap::Unglued]).collect();
        let music = Composition::new(5, Scene::Pulse.controls());
        let mut performer = listened_to(music, hertz, &taps);
        let (mut apart, mut loud) = (0.0, 0.0);
        for _ in 0..60 * SECOND {
            performer.render();
            let mut sum = performer.heard_at(Tap::Unglued).clone();
            loud += power(&sum);
            for id in performer.stems() {
                sum.add(performer.stem(id), Gain::constant(-1.0));
            }
            apart += power(&sum);
        }
        assert_eq!(performer.take_faults(), [""; 0]);
        let apart = 10.0 * (apart / loud).log10();
        println!("{hertz} Hz: stems are {apart:.0} dB apart from the mix");
        assert!(apart < -120.0, "{hertz} Hz: {apart:.0} dB");
    }
}

#[test]
fn mix_has_its_gain_from_the_first_sample_on() {
    let loudest = LevelRange::new(amount(1000), amount(1000)).expect("a valid range");
    let mut controls = unchanging();
    controls.levels = PerElement::from_fn(|_| loudest);
    let mut performer = listened_to(Composition::new(5, controls), 48_000, &[Tap::Mix]);
    let room = f64::from(room(&controls.levels));
    assert!(room < 0.63, "{room}");
    // The master doubles it.
    let expected = 20.0 * (2.0 * room).log10();
    // The output of a core fades in for longer than that, and this looks at both sides of the gain.
    let (mut before, mut after) = (0.0, 0.0);
    for _ in 0..SECOND / 10 {
        performer.render();
        before += power(performer.heard_at(Tap::Mix));
        after += power(performer.output());
    }
    let gain = 10.0 * (after / before).log10();
    assert!(
        (gain - expected).abs() < 0.1,
        "{gain:.2} dB, not {expected:.2}"
    );
}
