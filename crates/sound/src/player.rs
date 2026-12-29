//! The graph while it plays.

use soundscape_engine::{WrittenBlock, audio::StereoBlock, chance::Chance, time::SampleTime};
use tonemill::{
    Audio, ControlStep,
    audio::{AudioIo, AudioSide},
    condition::Condition,
    control::{ControlSide, Core},
    edit::{self, Edit},
    graph::NodeId,
    node::Session,
    profile::Profile,
    registry::Registry,
};

use crate::{
    arrangement::{Arrangement, Message, Parameter, TimedMessage},
    clock::Clock,
    graph::{self, Tap},
    own::OwnInstrument,
};

/// Samples in a control step, at every rate.
pub(crate) const STEP: usize = 128;

/// Faults that are kept until somebody asks. One is often followed by many like it.
pub(crate) const MOST_FAULTS: usize = 16;

/// Plays blocks of music through a graph. Whoever tells it of them has to be
/// [ahead](Self::knows_enough) of the sound.
#[derive(Debug)]
pub(crate) struct Player {
    arrangement: Arrangement,
    control: ControlSide<f32>,
    audio: AudioSide<f32>,
    clock: Clock,
    sinks: Sinks,
    faults: Vec<String>,
}

impl Player {
    /// Begins at the beginning of the clock. The arrangement has followed every block that begins
    /// within the first control step. `types` get their own instrument, and `taps` are places in the
    /// graph where somebody listens. The profile says how much to spend on fidelity.
    pub(crate) fn new(
        mut arrangement: Arrangement,
        clock: Clock,
        chance: Chance,
        taps: &[Tap],
        types: impl FnOnce(OwnInstrument) -> Registry<f32>,
        profile: Profile,
    ) -> Self {
        let time = clock.moment(tonemill::Flicks::ZERO);
        // An edit comes too late for the first step, so what begins there is in the graph already.
        let mut graph = graph::without_instruments();
        for tap in taps {
            tap.add_to(&mut graph);
        }
        let mut others = Vec::new();
        while let Some(timed) = arrangement.next_before(STEP as u64) {
            match timed.message {
                Message::Edit(changes) => {
                    for change in changes {
                        match change {
                            edit::Change::AddNode { id, node, .. } => {
                                graph.nodes.insert(id, node);
                            }
                            edit::Change::AddEdge { id, edge, .. } => {
                                graph.edges.insert(id, edge);
                            }
                            _ => unreachable!("no track is over within a step"),
                        }
                    }
                }
                // What is so from the start. The core would go there from other values.
                Message::Gain(edge, gain) if timed.time == time => {
                    let edge = graph.edges.get_mut(&edge).expect("it is in the graph");
                    edge.gain = gain.into();
                }
                Message::Value(Parameter { node, name, place }, value) if timed.time == time => {
                    let node = graph.nodes.get_mut(&node).expect("it is in the graph");
                    node.values.insert_by_name(name, place, value);
                }
                _ => others.push(timed),
            }
        }

        let step = ControlStep::new(STEP).expect("a power of two");
        let session = Session::new(clock.sample_rate());
        let session = session.with_step(step).with_profile(profile);
        let types = types(OwnInstrument { clock, chance });
        let core = Core::new(session, types).start(&graph);
        let (control, audio) = core.expect("a graph of known types");
        let sinks = [graph::OUT]
            .into_iter()
            .chain(taps.iter().map(|tap| tap.sink()));
        let mut player = Self {
            arrangement,
            control,
            audio,
            clock,
            sinks: Sinks(sinks.map(|sink| (sink, StereoBlock::SILENCE)).collect()),
            faults: Vec::new(),
        };
        for timed in others {
            player.send(timed);
        }
        player
    }

    /// Whether it can go on to this moment without anything that comes too late, if it was told of
    /// every block before `known`: up to the end of the control step, and for edits one step more.
    pub(crate) fn knows_enough(&self, known: SampleTime, until: SampleTime) -> bool {
        let step = STEP as u64;
        let end = self.clock.sample(until).next_multiple_of(step);
        self.clock.sample(known) >= end + step
    }

    /// Takes the next block of the music.
    pub(crate) fn follow(&mut self, block: &WrittenBlock<'_>) {
        self.arrangement.follow(block);
        while let Some(timed) = self.arrangement.next_before(u64::MAX) {
            self.send(timed);
        }
    }

    /// Samples by which all sinks give the sound late, because the master looks ahead.
    pub(crate) fn latency(&self) -> usize {
        let latency = self.control.latency();
        latency.sample(self.clock.sample_rate()) as usize
    }

    /// Computes the sound from one moment to another, which is no more than a block. They follow on
    /// from call to call.
    pub(crate) fn render(&mut self, start: SampleTime, end: SampleTime) {
        let samples = (self.clock.sample(end) - self.clock.sample(start)) as usize;
        for (_, block) in &mut self.sinks.0 {
            block.silence(samples);
        }
        self.audio.compute(samples, &mut self.sinks);
        self.find_faults(end);
    }

    /// What a sink got last. It is silence if there is no such sink.
    pub(crate) fn heard_at(&self, sink: NodeId) -> &StereoBlock {
        self.sinks.heard_at(sink)
    }

    /// What went wrong since somebody asked last.
    pub(crate) fn take_faults(&mut self) -> Vec<String> {
        std::mem::take(&mut self.faults)
    }

    fn send(&mut self, timed: TimedMessage) {
        let time = self.clock.time(timed.time);
        let control = &mut self.control;
        let sent = match timed.message {
            Message::Edit(changes) => send_edit(control, Edit::new(changes), time),
            Message::Note(node, action) => told(control.send_note(node, time, action)),
            Message::Value(Parameter { node, name, place }, value) => {
                told(control.send_value_by_name(node, name, place, time, &value))
            }
            Message::Curve(Parameter { node, name, place }, curve) => {
                told(control.send_curve_by_name(node, name, place, &curve))
            }
            Message::Gain(edge, gain) => told(control.send_gain(edge, time, gain)),
            Message::GainCurve(edge, curve) => told(control.send_gain_curve(edge, &curve)),
            Message::Transport(transport) => told(control.send_transport(transport)),
        };
        if let Err(reason) = sent {
            self.add_fault(format!("At tick {}: {reason}", timed.time.0));
        }
    }

    fn find_faults(&mut self, now: SampleTime) {
        for condition in self.control.take_conditions() {
            if !matches!(
                condition,
                Condition::EditApplied { .. } | Condition::EditOver { .. }
            ) {
                self.add_fault(format!("Before tick {}: {condition:?}", now.0));
            }
        }
    }

    fn add_fault(&mut self, fault: String) {
        if self.faults.len() < MOST_FAULTS {
            self.faults.push(fault);
        }
    }
}

fn send_edit(
    control: &mut ControlSide<f32>,
    edit: Edit,
    time: tonemill::Flicks,
) -> Result<(), String> {
    let preparer = told(control.preparer())?;
    let ready = told(preparer.prepare(edit))?;
    told(control.send_edit(ready, time).map(|_| ()))
}

/// The reason in words, if something was not sent.
fn told<T>(sent: Result<T, impl std::fmt::Display>) -> Result<T, String> {
    sent.map_err(|error| error.to_string())
}

/// The block that every sink of the graph gave last.
#[derive(Debug)]
struct Sinks(Vec<(NodeId, StereoBlock)>);

impl Sinks {
    /// Silence if there is no such sink.
    fn heard_at(&self, sink: NodeId) -> &StereoBlock {
        let block = self.0.iter().find(|(id, _)| *id == sink);
        block.map_or(&StereoBlock::SILENCE, |(_, block)| block)
    }
}

impl AudioIo<f32> for Sinks {
    fn write(&mut self, sink: NodeId, first: usize, sound: Audio<'_, f32>) {
        let mut blocks = self.0.iter_mut();
        let block = blocks.find(|(id, _)| *id == sink);
        let (_, block) = block.expect("every sink has a place");
        let [left, right] = sound.channel_array().expect("the sink is in stereo");
        for (channel, sound) in [(&mut block.left, left), (&mut block.right, right)] {
            channel[first..first + sound.len()].copy_from_slice(sound);
        }
    }
}
