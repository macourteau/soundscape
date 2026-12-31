use std::collections::BTreeSet;

use soundscape_engine::{
    audio::{BLOCK, Rate, SAMPLE_RATE, StereoBlock},
    event::{Event, TimedEvent},
    harmony::HarmonicPlan,
    instruments::MORPH,
    time::SampleTime,
};
use tonemill::{
    Audio, Bars, ControlStep, Flicks, Meter,
    audio::{AudioIo, AudioSide},
    control::{ControlSide, Core},
    curve::{Curve, Point, Shape},
    graph::{Edge, EdgeId, Graph, NodeId, NodeSpec},
    nodes::sink,
    registry::Registry,
};

use super::*;
use crate::{
    arrangement,
    direct::{Direct, difference, own},
    player::STEP,
};

const NODE: NodeId = NodeId::from_name("instrument");

/// Somewhere in the music, not at the start of a stretch in which settings stay as they are.
const BEGINS: SampleTime = SampleTime(100_003 * BLOCK as u64);

/// Ticks in each take: 4 seconds.
const LENGTH: u64 = 4 * SAMPLE_RATE as u64;

/// Ticks in which the output of a core fades in.
const FADES_IN: u64 = SAMPLE_RATE as u64 / 100;

/// A take: how one instrument is played.
struct Take {
    id: InstrumentId,
    /// What it turns into, and when that began.
    turns: Option<(InstrumentId, SampleTime)>,
    clock: Clock,
    chance: Chance,
    /// In order.
    events: Vec<TimedEvent>,
}

/// The brightness in the block that begins at a moment.
///
/// It moves only at the rate of the clock. A node gets one value for each control step, which lasts
/// longer than a block at a lower rate.
fn brightness(now: SampleTime, rate: Rate) -> f32 {
    if rate == Rate::CLOCK {
        0.4 + 0.3 * ((now - BEGINS) as f32 / LENGTH as f32)
    } else {
        0.6
    }
}

fn is_ping_pong(now: SampleTime) -> bool {
    now - BEGINS >= 384 * BLOCK as u64
}

fn tempo_at(now: SampleTime) -> Tempo {
    Tempo::from_bpm(if now - BEGINS < LENGTH / 2 { 60 } else { 83 })
}

impl Take {
    fn of(id: InstrumentId, rate: Rate) -> Self {
        let clock = Clock::new(BEGINS, rate);
        let element = id.definition().element;
        // The second note repeats the first, and the last one is new.
        let pitches: [u8; 4] = match element {
            Element::Percussion => [36, 36, 42, 38],
            Element::Bass => [38, 38, 45, 41],
            Element::Bells => [69, 69, 74, 77],
            _ => [57, 57, 64, 60],
        };
        let harmony = |root: u8, next: u8, ends: u64| {
            let chord = |root| Chord::new(PitchClass::C.up(root), &[3, 7, 10]);
            Event::Harmony(HarmonicPlan {
                chord: chord(root),
                next: chord(next),
                chord_ends: BEGINS + ends,
                ..Music::default().harmony
            })
        };
        let id_of = |number: u8| NoteId(u32::from(number) + 7);
        let start = |number: u8| {
            Event::NoteOn(Note {
                id: id_of(number),
                element,
                pitch: Pitch(pitches[usize::from(number)]),
                velocity: Velocity(70 + 10 * number),
            })
        };
        let end = |number| Event::NoteOff {
            element,
            id: id_of(number),
        };
        let events = [
            (0, harmony(2, 5, 70_011)),
            (3_037, start(0)),
            (30_001, start(1)),
            (30_001, end(0)),
            (60_250, start(2)),
            (70_011, harmony(5, 0, 900_000)),
            (81_920, end(1)),
            (90_005, start(3)),
            (90_100, end(2)),
            (150_123, end(3)),
        ];
        // At other rates, a node knows only the tick that is nearest to the sample.
        let nearest = |tick| clock.tick(clock.sample(BEGINS + tick));
        Self {
            id,
            turns: None,
            clock,
            chance: Chance::new(11),
            events: events
                .map(|(tick, event)| TimedEvent {
                    time: nearest(tick),
                    event,
                })
                .into(),
        }
    }

    fn blocks() -> impl Iterator<Item = SampleTime> {
        (0..LENGTH / BLOCK as u64).map(|block| BEGINS + block * BLOCK as u64)
    }

    fn turn(&self, now: SampleTime) -> Turn {
        self.turns
            .map_or(Turn::none(self.id), |(into, since)| Turn {
                from: self.id,
                into,
                progress: (now - since) as f32 / MORPH as f32,
            })
    }

    /// The sound of the instrument without a graph.
    fn directly(&self) -> [Vec<f32>; 2] {
        let mut direct = Direct::new(self.id, self.clock, self.chance);
        let turns = self.turns.map(|(instrument, since)| TimedEvent {
            time: since,
            event: Event::Instrument {
                element: self.id.definition().element,
                instrument,
                gradual: true,
            },
        });
        let events: Vec<_> = turns
            .into_iter()
            .chain(self.events.iter().copied())
            .collect();
        let mut rest = &events[..];
        let mut heard = [Vec::new(), Vec::new()];
        let mut now = Transport::new(BEGINS, 0, tempo_at(BEGINS));
        for start in Self::blocks() {
            now = Transport::new(start, now.at(start).position(), tempo_at(start));
            if is_ping_pong(start) {
                direct.music.short_echo = ShortEcho::PingPong;
            }
            let count = rest.partition_point(|timed| timed.time < start + BLOCK as u64);
            let events;
            (events, rest) = rest.split_at(count);
            let block = direct.block(now, events, brightness(start, self.clock.rate()));
            heard[0].extend_from_slice(&block.left);
            heard[1].extend_from_slice(&block.right);
        }
        heard
    }

    fn node_type(&self) -> OwnInstrument {
        OwnInstrument {
            clock: self.clock,
            chance: self.chance,
        }
    }

    /// The events in the terms of the core.
    fn actions(&self) -> impl Iterator<Item = (SampleTime, NoteAction)> {
        self.events.iter().map(|timed| {
            let action = match &timed.event {
                Event::Harmony(plan) => arrangement::harmony(plan, self.clock),
                Event::NoteOn(note) => arrangement::start(*note),
                Event::NoteOff { id, .. } => arrangement::end(*id, Amount::HALF),
                other => unreachable!("no take has {other:?}"),
            };
            (timed.time, action)
        })
    }

    /// A core that plays the instrument as a node, and has been told everything.
    fn core(&self) -> (ControlSide<f32>, AudioSide<f32>) {
        let clock = self.clock;
        let out = NodeId::from_name("out");
        let mut node = NodeSpec::new(NAME)
            .with_setting(INSTRUMENT, number_of(self.id))
            .with_value(BRIGHTNESS, Ratio(brightness(BEGINS, clock.rate()).into()));
        if let Some((into, _)) = self.turns {
            node = node.with_value(INTO, number_of(into));
        }
        let mut graph = Graph::default();
        graph
            .nodes
            .extend([(NODE, node), (out, NodeSpec::new(sink::NAME))]);
        let edge = Edge::new((NODE, OUT), (out, sink::IN));
        graph.edges.insert(EdgeId::from_name("out"), edge);

        let step = ControlStep::new(STEP).expect("a power of two");
        let session = Session::new(clock.sample_rate()).with_step(step);
        let mut types = Registry::new();
        types.insert(self.node_type()).expect("the only type");
        let core = Core::new(session, types).with_queue_size(10_000);
        let (mut control, audio) = core.start(&graph).expect("a graph");

        if self.turns.is_some() {
            let point = |time| {
                let progress = Ratio(self.turn(time).progress.into());
                Point::new(clock.time(time), progress, Shape::Linear)
            };
            let points = [BEGINS, BEGINS + LENGTH].map(point);
            let curve = Curve::new(Flicks::ZERO, points).expect("a line");
            control.send_curve(NODE, PROGRESS, &curve).expect("room");
        }
        let speed = |now| tonemill::Tempo::from_milli_bpm(tempo_at(now).milli_bpm());
        let speed = |now| speed(now).expect("not 0");
        let bars = Bars::from(Meter::new(4, 4).expect("a meter"));
        let mut transport = tonemill::Transport::new(clock.sample_rate(), speed(BEGINS), bars)
            .started(Flicks::ZERO);
        // A change wherever the sound is cut anyway keeps the node awake, as the instrument is in the
        // engine.
        let steps = (0..clock.sample(BEGINS + LENGTH)).step_by(STEP);
        let blocks = Self::blocks().map(|start| clock.sample(start));
        for sample in steps.chain(blocks).collect::<BTreeSet<_>>() {
            let time = Flicks::from_sample(sample, clock.sample_rate());
            transport = transport.with_tempo(time, speed(clock.tick(sample)));
            control.send_transport(transport).expect("room");
        }
        for start in Self::blocks() {
            let time = clock.time(start);
            let bright = Ratio(brightness(start, clock.rate()).into());
            control
                .send_value(NODE, BRIGHTNESS, time, bright)
                .expect("room");
            let ping_pong = is_ping_pong(start);
            control
                .send_value(NODE, PING_PONG, time, ping_pong)
                .expect("room");
        }
        for (time, action) in self.actions() {
            control
                .send_note(NODE, clock.time(time), action)
                .expect("room");
        }
        (control, audio)
    }

    /// The sound of the instrument as a node.
    fn as_node(&self) -> [Vec<f32>; 2] {
        let (mut control, mut audio) = self.core();
        let mut heard = Heard::default();
        let samples = self.clock.sample(BEGINS + LENGTH) as usize;
        audio.compute(samples, &mut heard);
        let conditions = control.take_conditions();
        assert!(conditions.is_empty(), "{:?}: {conditions:?}", self.id);
        heard.0
    }

    /// How far the two are apart, in decibels, once the output of the core has faded in.
    fn difference(&self) -> f64 {
        let skipped = self.clock.sample(BEGINS + 2 * FADES_IN) as usize;
        let [node, direct] = [self.as_node(), self.directly()]
            .map(|sound| sound.map(|channel| channel[skipped..].to_vec()));
        difference(&node, &direct)
    }
}

#[derive(Default)]
struct Heard([Vec<f32>; 2]);

impl AudioIo<f32> for Heard {
    fn write(&mut self, _: NodeId, _: usize, sound: Audio<'_, f32>) {
        for (heard, sound) in self.0.iter_mut().zip(sound.channels()) {
            heard.extend_from_slice(sound);
        }
    }
}

fn rate(hertz: u32) -> Rate {
    Rate::new(hertz).expect("a rate in the range")
}

/// Another instrument that it can turn into.
fn partner(id: InstrumentId) -> Option<InstrumentId> {
    own().find(|&other| other != id && id.resembles(other))
}

#[test]
fn instruments_sound_as_they_do_without_a_graph() {
    // Control steps are shorter than a block at the last rate, and longer at the two before.
    for hertz in [48_000, 44_100, 8_000, 192_000] {
        for id in own() {
            let apart = Take::of(id, rate(hertz)).difference();
            let least = if hertz == 48_000 { -140.0 } else { -90.0 };
            assert!(apart < least, "{id:?} at {hertz} Hz: {apart:.1} dB");
        }
    }
}

/// The difference is in the progress. A node knows it for the end of a control step, and in a long
/// note the least difference in pitch adds up.
#[test]
fn instruments_turn_into_others_as_they_do_without_a_graph() {
    for hertz in [48_000, 44_100, 8_000] {
        for id in own() {
            let Some(into) = partner(id) else {
                continue;
            };
            let mut take = Take::of(id, rate(hertz));
            take.turns = Some((into, SampleTime(BEGINS.0 - MORPH * 2 / 5)));
            let apart = take.difference();
            assert!(apart < -35.0, "{id:?} at {hertz} Hz: {apart:.1} dB");
        }
    }
}

#[test]
fn settings_name_no_instrument_that_another_node_plays() {
    let node_type = Take::of(InstrumentId::Velvet, Rate::CLOCK).node_type();
    let graph = |id| {
        let node = NodeSpec::new(NAME).with_setting(INSTRUMENT, number_of(id));
        let mut graph = Graph::default();
        graph.nodes.insert(NODE, node);
        graph
    };
    let is_taken = |id| {
        let mut types = Registry::new();
        types.insert(node_type).expect("the only type");
        let session = Session::new(node_type.clock.sample_rate());
        Core::<f32>::new(session, types).start(&graph(id)).is_ok()
    };
    assert!(is_taken(InstrumentId::Velvet));
    assert!(!is_taken(InstrumentId::Sub));
}

#[test]
fn nothing_allocates() {
    for id in own() {
        for hertz in [48_000, 8_000] {
            let mut take = Take::of(id, rate(hertz));
            take.turns = partner(id).map(|into| (into, SampleTime(BEGINS.0 - MORPH / 2)));
            let (_control, mut audio) = take.core();
            let frames = take.clock.sample(BEGINS + LENGTH) as usize;
            let mut heard = Heard([0, 1].map(|_| Vec::with_capacity(frames)));
            let allocations = allocation_counter::measure(|| audio.compute(frames, &mut heard));
            assert_eq!(allocations.count_total, 0, "{id:?} at {hertz} Hz");
        }
    }
}

#[test]
fn note_that_gives_way_falls_faster_than_a_released_one() {
    let take = Take::of(InstrumentId::Velvet, Rate::CLOCK);
    let [gives_way, released] = [GIVES_WAY, Amount::HALF].map(|velocity| {
        let mut state = State::new(take.id, &take.node_type());
        let mut last = StereoBlock::SILENCE;
        // Its attack is over after a second, and it is heard 0.3 seconds after its end.
        for (number, start) in Take::blocks().take(490).enumerate() {
            let position = start - BEGINS;
            state.go_to(
                Transport::new(start, position, tempo_at(BEGINS)),
                Turn::none(take.id),
            );
            let action = match number {
                0 => Some(arrangement::start(Note {
                    id: NoteId(1),
                    element: Element::Bass,
                    pitch: Pitch(38),
                    velocity: Velocity(100),
                })),
                375 => Some(arrangement::end(NoteId(1), velocity)),
                _ => None,
            };
            if let Some(action) = action {
                state.hear(&action, 0.5, take.clock);
            }
            last = StereoBlock::SILENCE;
            let out = StereoMut {
                left: &mut last.left,
                right: &mut last.right,
                ticks: BLOCK,
            };
            state.instrument.render(0.5, &state.music, out);
        }
        last.peak()
    });
    assert!(gives_way < 0.5 * released, "{gives_way} {released}");
}

#[test]
fn state_goes_on_after_it_was_stored() {
    for id in own() {
        let take = Take::of(id, Rate::CLOCK);
        let turn = partner(id).map_or(Turn::none(id), |into| Turn {
            from: id,
            into,
            progress: 0.4,
        });
        // The sound of all blocks before and after the last note began.
        let middle = BEGINS + 700 * BLOCK as u64;
        let play = |state: &mut State, is_heard: &dyn Fn(SampleTime) -> bool| {
            let mut heard = Vec::new();
            for start in Take::blocks().filter(|&start| is_heard(start)) {
                state.go_to(
                    Transport::new(start, start - BEGINS, tempo_at(BEGINS)),
                    turn,
                );
                for (time, action) in take.actions() {
                    if (start..start + BLOCK as u64).contains(&time) {
                        state.hear(&action, 0.5, take.clock);
                    }
                }
                let mut block = StereoBlock::SILENCE;
                let out = StereoMut {
                    left: &mut block.left,
                    right: &mut block.right,
                    ticks: BLOCK,
                };
                state.instrument.render(0.5, &state.music, out);
                heard.extend(block.left.iter().chain(&block.right).map(|s| s.to_bits()));
            }
            heard
        };
        let mut state = State::new(id, &take.node_type());
        play(&mut state, &|start| start < middle);
        let stored = postcard::to_allocvec(&state).expect("it can be stored");
        let mut restored = postcard::from_bytes(&stored).expect("it can be read");
        let [before, after] =
            [&mut state, &mut restored].map(|state| play(state, &|start| start >= middle));
        assert!(before == after, "{id:?}");
    }
}
