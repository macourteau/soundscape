//! Plays music that a test makes up, and lets it put something else in the place of the instruments.

use soundscape_engine::{
    Transport, WrittenBlock,
    audio::{BLOCK, Rate, SAMPLE_RATE},
    chance::Chance,
    element::Element,
    event::{Event, TimedEvent},
    instruments::{InstrumentId, InstrumentSet},
    scenes::{Amount, Controls, LevelRange, Scene},
    test_sound::Recording,
    time::SampleTime,
};
use tonemill::{
    NoteAction,
    node::{
        Activity, AudioOutput, MakeNode, Node, NodeDescription, NodeError, NodeType, Place,
        Session, Start, Stretch,
    },
    nodes::{
        additive::{self, Additive, Beating},
        noise::Noise,
        synthesizer::StartPhase,
        tuned_noise::TunedNoise,
    },
    parameter::{Descriptions, Values},
    profile::Profile,
    registry::Registry,
};

use crate::{
    arrangement::Arrangement,
    clock::Clock,
    graph::Tap,
    own::{self, OwnInstrument},
    player::{Player, STEP},
    quality::Quality,
};

/// Rates that differ in all that matters: the lowest, a common one that is not that of the clock, the
/// clock's and the highest.
pub(crate) const RATES: [u32; 4] = [8_000, 44_100, 48_000, 192_000];

/// The quality that a listener gets at a rate. The page has only the rate of the clock.
pub(crate) fn quality(rate: Rate) -> Profile {
    let quality = if rate == Rate::CLOCK {
        Quality::Live
    } else {
        Quality::File
    };
    quality.profile()
}

/// The cases of a test with the rates to try them at: all at that of the clock, and the first at every
/// other. The highest rate alone takes four times as long as the clock's.
pub(crate) fn at_rates<T: Copy>(cases: impl IntoIterator<Item = T>) -> Vec<(u32, T)> {
    let cases: Vec<_> = cases.into_iter().collect();
    let others = RATES.into_iter().filter(|&rate| rate != SAMPLE_RATE);
    let first = others.filter_map(|rate| cases.first().map(|&case| (rate, case)));
    let all = cases.iter().map(|&case| (SAMPLE_RATE, case));
    first.chain(all).collect()
}

/// Events of a test, which last from the start of a timeline.
pub(crate) struct Stage {
    player: Player,
    clock: Clock,
    pub(crate) controls: Controls,
    /// The start of the block that is rendered next.
    now: SampleTime,
    /// The start of the next block that the player is not told of.
    ahead: Transport,
    /// Those that it is not told of, in order.
    events: Vec<TimedEvent>,
    /// The end of what somebody has listened to.
    listened: SampleTime,
    /// What was rendered at each place in the graph and nobody has listened to yet.
    waiting: Vec<(Tap, Recording)>,
    /// Samples at the start of that which come before the music, because the sound is late.
    late: usize,
}

impl Stage {
    /// What happens at the very beginning is in force there already, as where music is taken up again.
    pub(crate) fn new(
        rate: Rate,
        controls: Controls,
        events: Vec<TimedEvent>,
        taps: &[Tap],
        types: impl FnOnce(OwnInstrument) -> Registry<f32>,
    ) -> Self {
        let now = SampleTime(0);
        let clock = Clock::new(now, rate);
        let chance = Chance::new(1);
        let mut ahead = Transport::start(controls.tempo);
        let mut events = events;
        let in_force: Vec<_> = events
            .drain(..events.partition_point(|timed| timed.time == now))
            .collect();
        let mut arrangement = Arrangement::new(clock, ahead, chance, &controls, &in_force);
        while clock.sample(ahead.time()) < STEP as u64 {
            let block = take_block(&mut events, ahead);
            arrangement.follow(&WrittenBlock {
                start: ahead,
                controls,
                events: &block,
            });
            ahead = ahead.after_block();
        }
        let player = Player::new(
            arrangement,
            clock,
            chance,
            taps,
            types,
            quality(clock.rate()),
        );
        let nothing = |&tap| (tap, Recording::default());
        Self {
            late: player.latency(),
            player,
            clock,
            controls,
            now,
            ahead,
            events,
            listened: now,
            waiting: taps.iter().map(nothing).collect(),
        }
    }

    /// Goes on for some seconds, and returns what is heard at these places.
    pub(crate) fn listen<const COUNT: usize>(
        &mut self,
        seconds: f64,
        taps: [Tap; COUNT],
    ) -> [Recording; COUNT] {
        let end = self.listened + (seconds * f64::from(SAMPLE_RATE)) as u64;
        // Only whole blocks.
        let end = SampleTime(end.0.next_multiple_of(BLOCK as u64));
        let samples = (self.clock.sample(end) - self.clock.sample(self.listened)) as usize;
        self.listened = end;
        let late = std::mem::take(&mut self.late);
        while self.waiting[0].1.left.len() < late + samples {
            self.render();
        }
        assert_eq!(self.player.take_faults(), [""; 0], "{:?}", self.clock);
        let heard: Vec<_> = self
            .waiting
            .iter_mut()
            .map(|(tap, sound)| {
                let sides = [&mut sound.left, &mut sound.right];
                let [left, right] = sides.map(|side| {
                    side.drain(..late);
                    side.drain(..samples).collect()
                });
                (*tap, Recording { left, right })
            })
            .collect();
        taps.map(|tap| {
            let place = heard.iter().find(|(other, _)| *other == tap);
            place.expect("the stage was made with it").1.clone()
        })
    }

    /// Goes on for a block.
    fn render(&mut self) {
        let next = self.now + BLOCK as u64;
        while !self.player.knows_enough(self.ahead.time(), next) {
            let start = self.ahead.steer(self.controls.tempo);
            let events = take_block(&mut self.events, start);
            self.player.follow(&WrittenBlock {
                start,
                controls: self.controls,
                events: &events,
            });
            self.ahead = start.after_block();
        }
        self.player.render(self.now, next);
        self.now = next;
        for (tap, sound) in &mut self.waiting {
            sound.push(self.player.heard_at(tap.sink()));
        }
    }
}

/// The events of the block that begins now.
fn take_block(events: &mut Vec<TimedEvent>, now: Transport) -> Vec<TimedEvent> {
    let end = now.time() + BLOCK as u64;
    events
        .drain(..events.partition_point(|timed| timed.time < end))
        .collect()
}

/// A slider that stays where it is, in thousandths.
pub(crate) fn fixed(level: u16) -> LevelRange {
    let level = Amount::try_from(level).expect("a valid amount");
    LevelRange::new(level, level).expect("a valid range")
}

/// Controls with these elements at a level, and all others switched off.
pub(crate) fn only(levels: &[(Element, u16)]) -> Controls {
    let mut controls = Scene::Everyday.controls();
    for element in Element::ALL {
        let level = levels.iter().find(|(other, _)| *other == element);
        controls.levels[element] = fixed(level.map_or(0, |(_, level)| *level));
    }
    controls
}

/// The first instrument of an element, from the beginning on.
pub(crate) fn instrument(element: Element) -> TimedEvent {
    let mut instruments = InstrumentSet::all_for(element).iter();
    TimedEvent {
        time: SampleTime(0),
        event: Event::Instrument {
            element,
            instrument: instruments.next().expect("every element has one"),
            gradual: false,
        },
    }
}

/// Something that takes the place of a node type for instruments in the graph.
struct Double<T, M> {
    real: T,
    /// Makes a node for what the settings say.
    make: M,
}

impl<T, M> NodeType for Double<T, M>
where
    T: NodeType,
    M: Send + Sync + 'static,
{
    type Settings = T::Settings;

    fn name(&self) -> &'static str {
        self.real.name()
    }

    fn text(&self) -> &'static str {
        self.real.text()
    }

    fn settings(&self) -> Result<Descriptions, NodeError> {
        self.real.settings()
    }

    fn read(&self, settings: &Values) -> Result<T::Settings, NodeError> {
        self.real.read(settings)
    }

    fn describe(&self, of: &T::Settings, session: &Session) -> Result<NodeDescription, NodeError> {
        self.real.describe(of, session)
    }
}

impl<T, M, N> MakeNode<f32> for Double<T, M>
where
    T: NodeType,
    M: Fn(&T::Settings, &Start<'_>) -> Result<N, NodeError> + Send + Sync + 'static,
    N: Node<f32>,
{
    fn make(&self, of: &T::Settings, start: &Start<'_>) -> Result<impl Node<f32>, NodeError> {
        (self.make)(of, start)
    }
}

/// What the place that a double takes tells about the instrument.
#[derive(Debug)]
pub(crate) enum Role {
    /// It is an own one.
    Own(InstrumentId),
    /// It is made of partials. Drones and basses have a value of their own here.
    Partials(Place<Beating>, Place<StartPhase>),
    /// The only node type of an element.
    Noise(Element),
}

impl Role {
    /// The element that the node plays, by its values in a control step.
    fn element(&self, controls: &tonemill::node::Controls<'_, f32>) -> Element {
        match *self {
            Self::Own(id) => id.definition().element,
            Self::Noise(element) => element,
            Self::Partials(beating, start_phase) => {
                if controls.parameter(beating).now == Beating::GivesWayToChord {
                    Element::Drone
                } else if controls.parameter(start_phase).now == StartPhase::Fixed {
                    Element::Bass
                } else {
                    Element::Pads
                }
            }
        }
    }
}

/// The node types of the graph with doubles for all instruments.
pub(crate) fn doubles<N: Node<f32>>(
    own: OwnInstrument,
    make: impl Fn(Role, &Start<'_>) -> Result<N, NodeError> + Clone + Send + Sync + 'static,
) -> Registry<f32> {
    let [partials, tuned, noise] = [make.clone(), make.clone(), make.clone()];
    crate::graph::types_with(
        Double {
            real: own,
            make: move |id: &InstrumentId, start: &Start<'_>| make(Role::Own(*id), start),
        },
        Double {
            real: Additive,
            make: move |_: &_, start: &Start<'_>| {
                let beating = start.place(additive::BEATING)?;
                let start_phase = start.place(additive::START_PHASE)?;
                partials(Role::Partials(beating, start_phase), start)
            },
        },
        Double {
            real: TunedNoise,
            make: move |_: &_, start: &Start<'_>| tuned(Role::Noise(Element::TunedNoise), start),
        },
        Double {
            real: Noise,
            make: move |(): &_, start: &Start<'_>| noise(Role::Noise(Element::Noise), start),
        },
    )
}

/// Lets every instrument play a sound that follows from its element and the time in seconds.
pub(crate) fn playing(
    sound: impl Fn(Element, f64) -> [f64; 2] + Copy + Send + Sync + 'static,
) -> impl FnOnce(OwnInstrument) -> Registry<f32> {
    move |own| {
        doubles(own, move |role, start| {
            Ok(Sounds {
                role,
                element: Element::Noise,
                sound,
                output: start.place(own::OUT)?,
            })
        })
    }
}

struct Sounds<F> {
    role: Role,
    /// Known from the start of the first control step on.
    element: Element,
    sound: F,
    output: Place<AudioOutput>,
}

impl<F: Fn(Element, f64) -> [f64; 2] + Send + 'static> Node<f32> for Sounds<F> {
    fn begin_step(&mut self, controls: &tonemill::node::Controls<'_, f32>) {
        self.element = self.role.element(controls);
    }

    fn compute(&mut self, stretch: &mut Stretch<'_, f32>) {
        let rate = f64::from(stretch.session().rate().hz());
        let first = stretch.sample();
        let mut output = stretch.output(self.output);
        let [left, right] = output.channel_array_mut().expect("the output is stereo");
        for (sample, (left, right)) in (first..).zip(left.iter_mut().zip(right)) {
            let sound = (self.sound)(self.element, sample as f64 / rate);
            [*left, *right] = sound.map(|sound| sound as f32);
        }
    }

    fn end_step(&mut self) -> Activity {
        Activity::Sounding
    }
}

/// Lets every instrument play a sound from the start of each note on, which follows from its key and
/// the seconds since then.
pub(crate) fn striking(
    sound: impl Fn(u8, f64) -> [f64; 2] + Copy + Send + Sync + 'static,
) -> impl FnOnce(OwnInstrument) -> Registry<f32> {
    move |own| {
        doubles(own, move |_, start| {
            Ok(Strikes {
                sound,
                notes: Vec::new(),
                output: start.place(own::OUT)?,
            })
        })
    }
}

struct Strikes<F> {
    sound: F,
    /// The sample on which each note began, and its key.
    notes: Vec<(u64, u8)>,
    output: Place<AudioOutput>,
}

impl<F: Fn(u8, f64) -> [f64; 2] + Send + 'static> Node<f32> for Strikes<F> {
    fn compute(&mut self, stretch: &mut Stretch<'_, f32>) {
        let started = stretch
            .notes()
            .iter()
            .filter_map(|event| match event.action {
                NoteAction::Start { pitch, .. } => Some((event.sample, pitch.semitones() as u8)),
                _ => None,
            });
        self.notes.extend(started);
        let rate = f64::from(stretch.session().rate().hz());
        let first = stretch.sample();
        let mut output = stretch.output(self.output);
        let [left, right] = output.channel_array_mut().expect("the output is stereo");
        for (sample, (left, right)) in (first..).zip(left.iter_mut().zip(right)) {
            let mut sum = [0.0; 2];
            for &(start, key) in &self.notes {
                if let Some(since) = sample.checked_sub(start) {
                    let sound = (self.sound)(key, since as f64 / rate);
                    sum = [sum[0] + sound[0], sum[1] + sound[1]];
                }
            }
            [*left, *right] = sum.map(|sound| sound as f32);
        }
    }

    fn end_step(&mut self) -> Activity {
        Activity::Sounding
    }
}
