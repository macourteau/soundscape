use soundscape_engine::{
    audio::{BLOCK, Gain, SAMPLE_RATE},
    echo::ShortEcho,
    element::Element,
    event::Event,
    instruments::{InstrumentId, InstrumentSet},
    mixer::Smooth,
    scenes::{Amount, ControlChange, Controls, Scene},
    time::Tempo,
};

use tonemill::{
    node::{Activity, MakeNode, Node, NodeDescription, NodeError, NodeType, Start, Stretch},
    parameter::{Descriptions, Values},
};

use super::*;
use crate::direct::{Direct, difference};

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
}

/// An own instrument that makes no sound, so that hours take no time.
struct Silent(OwnInstrument);

impl NodeType for Silent {
    type Settings = InstrumentId;

    fn name(&self) -> &'static str {
        self.0.name()
    }

    fn text(&self) -> &'static str {
        self.0.text()
    }

    fn settings(&self) -> Result<Descriptions, NodeError> {
        self.0.settings()
    }

    fn read(&self, settings: &Values) -> Result<InstrumentId, NodeError> {
        self.0.read(settings)
    }

    fn describe(&self, id: &InstrumentId, session: &Session) -> Result<NodeDescription, NodeError> {
        self.0.describe(id, session)
    }
}

impl MakeNode<f32> for Silent {
    fn make(&self, _: &InstrumentId, _: &Start<'_>) -> Result<impl Node<f32>, NodeError> {
        Ok(Rests)
    }
}

struct Rests;

impl Node<f32> for Rests {
    fn compute(&mut self, _: &mut Stretch<'_, f32>) {}

    fn end_step(&mut self) -> Activity {
        Activity::Resting
    }
}

/// Minutes in which the listener changes something every few seconds, and then leaves the music
/// alone.
const RESTLESS: usize = 8;

/// Plays for some minutes, and checks that the performer keeps its lead and passes on every event.
fn listen(mut performer: Performer, minutes: usize) -> Seen {
    let what = format!("{:?}", performer.clock);
    let mut seen = Seen::default();
    for second in 0..minutes * 60 {
        if second / 60 % (2 * RESTLESS) < RESTLESS && second % 7 == 3 {
            for change in changes(second / 7) {
                performer.apply(change).expect("a valid change");
            }
        }
        for _ in 0..SECOND {
            performer.render();
            for timed in performer.events() {
                match timed.event {
                    Event::NoteOn(_) => seen.notes += 1,
                    Event::Instrument { gradual: true, .. } => seen.gradual += 1,
                    Event::Instrument { .. } => seen.sudden += 1,
                    Event::ShortEcho(_) => seen.echoes += 1,
                    _ => {}
                }
            }
        }
        assert_eq!(performer.take_faults(), [""; 0], "{what}, second {second}");
    }
    seen
}

#[test]
fn nothing_is_late_or_refused_in_an_hour_of_every_scene() {
    for hertz in RATES {
        for scene in Scene::ALL {
            let music = Composition::new(scene as u32 + 1, scene.controls());
            let types = |own| graph::types(Silent(own));
            let seen = listen(Performer::with_types(music, rate(hertz), types), 60);
            assert!(
                seen.notes > 1000 && seen.gradual > 0 && seen.sudden > 100 && seen.echoes > 5,
                "{scene:?} at {hertz} Hz: {seen:?}"
            );
        }
    }
}

#[test]
fn instruments_come_and_go_without_faults() {
    for hertz in RATES {
        let music = Composition::new(9, Scene::Pulse.controls());
        let seen = listen(Performer::resume(music, rate(hertz)), 3);
        assert!(seen.notes > 50 && seen.sudden > 20, "{hertz} Hz: {seen:?}");
    }
}

/// Every element with one instrument, so that none changes.
fn unchanging() -> Controls {
    let mut controls = Scene::Pulse.controls();
    for element in Element::ALL {
        controls.instruments[element] = every(element).take(1).collect();
    }
    controls
}

/// Goes on with music from where it is, once with a performer and once without a graph, and returns
/// how far the sounds are apart in each second. The first one is left out, as the output of a core
/// fades in.
fn differences(music: &Composition, hertz: u32, seconds: usize) -> Vec<f64> {
    let mut performer = Performer::resume(music.clone(), rate(hertz));
    let mut without = Without::resume(music.clone(), rate(hertz));
    let heard = |render: &mut dyn FnMut() -> StereoBlock| {
        let mut heard = [Vec::new(), Vec::new()];
        for _ in 0..SECOND {
            let block = render();
            heard[0].extend_from_slice(&block.left);
            heard[1].extend_from_slice(&block.right);
        }
        heard
    };
    let each = (0..seconds).map(|_| {
        let sound = heard(&mut || performer.render().clone());
        assert_eq!(performer.take_faults(), [""; 0]);
        difference(&sound, &heard(&mut || without.render()))
    });
    each.skip(1).collect()
}

/// Plays music in which every element has one instrument, which may turn into another one.
struct Without {
    music: Composition,
    clock: Clock,
    instruments: Vec<Direct>,
    brightness: Smooth,
    /// The echo that notes are tuned to, and the one to come with its time.
    echo: ShortEcho,
    next_echo: Option<(ShortEcho, SampleTime)>,
    /// What was in force at the start.
    joining: Vec<TimedEvent>,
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
            joining,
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
        let mut events = std::mem::take(&mut self.joining);
        events.extend(block.events);
        for timed in &mut events {
            match timed.event {
                Event::Instrument { gradual: true, .. } => {}
                Event::Instrument { instrument, .. } => {
                    self.instruments
                        .push(Direct::new(instrument, clock, chance));
                }
                // A node knows only the tick that is nearest to the sample.
                _ => {
                    let sample = clock.sample(timed.time.max(now));
                    timed.time = clock.tick(sample);
                }
            }
        }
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
    for element in [Element::Pads, Element::Drone, Element::Bells] {
        let mut controls = unchanging();
        controls.temperature = amount(1000);
        let id = every(element).next().expect("the element has one");
        let into = every(element).find(|&other| other != id && id.resembles(other));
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
        let mut performer = Performer::resume(music.clone(), rate(hertz));
        for _ in 0..60 * SECOND {
            assert_eq!(performer.time(), music.time());
            performer.render();
            assert_eq!(performer.events(), music.write().events);
        }
    }
}
