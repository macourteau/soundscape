#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use soundscape_engine::{
    Composition,
    audio::{Rate, StereoBlock},
    event::TimedEvent,
    scenes::{Change, ControlError},
    time::SampleTime,
};
use tonemill::{
    Audio, ControlStep,
    audio::{AudioIo, AudioSide},
    condition::Condition,
    control::{ControlSide, Core},
    edit::{self, Edit},
    graph::NodeId,
    node::Session,
    registry::Registry,
};

use crate::{
    arrangement::{Arrangement, Message, TimedMessage},
    clock::Clock,
    graph,
    own::OwnInstrument,
};

/// Samples in a control step, at every rate.
pub(crate) const STEP: usize = 128;

/// Faults that are kept until somebody asks. One is often followed by many like it.
const MOST_FAULTS: usize = 16;

/// Plays a timeline block by block: a [`Composition`] writes the music, and a graph of nodes plays
/// it.
///
/// The composition is always at least a control step ahead of the sound, because the graph has to
/// know early what changes. A step has 128 samples, so that is one block at the rate of the clock and
/// more at lower ones.
#[derive(Debug)]
pub struct Performer {
    composition: Composition,
    arrangement: Arrangement,
    control: ControlSide<f32>,
    audio: AudioSide<f32>,
    clock: Clock,
    /// The start of the block that is rendered next.
    time: SampleTime,
    /// Those that were written and not rendered yet.
    coming: VecDeque<TimedEvent>,
    /// Those of the block rendered last.
    events: Vec<TimedEvent>,
    output: StereoBlock,
    faults: Vec<String>,
}

impl Performer {
    /// Goes on with music from silence.
    ///
    /// Its events are exactly those to come. It begins with what is
    /// [in force](soundscape_engine::Playing::events): long notes that are held start again, and an
    /// instrument goes on turning into another one from where it is. Bells, leads and percussion that
    /// began earlier are left out.
    ///
    /// # Panics
    ///
    /// If the graph makes no sense, which is a mistake in this crate.
    #[must_use]
    pub fn resume(composition: Composition, rate: Rate) -> Self {
        Self::with_types(composition, rate, graph::types)
    }

    /// The same with other node types, which know their own instrument by the same description.
    fn with_types(
        mut composition: Composition,
        rate: Rate,
        types: impl FnOnce(OwnInstrument) -> Registry<f32>,
    ) -> Self {
        let time = composition.time();
        let clock = Clock::new(time, rate);
        let brightness = composition.steering().current(time).brightness.fraction();
        let playing = composition.playing().without_short_notes().events(time);
        let now = composition.transport();
        let mut arrangement = Arrangement::new(clock, now, brightness, &playing);

        // An edit comes too late for the first step, so what begins there is in the graph already.
        let mut coming = VecDeque::new();
        while clock.sample(composition.time()) < STEP as u64 {
            write(&mut composition, &mut arrangement, &mut coming);
        }
        let mut graph = graph::without_instruments();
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
                _ => others.push(timed),
            }
        }

        let step = ControlStep::new(STEP).expect("a power of two");
        let session = Session::new(clock.sample_rate()).with_step(step);
        let chance = composition.chance();
        let types = types(OwnInstrument { clock, chance });
        let core = Core::new(session, types).start(&graph);
        let (control, audio) = core.expect("a graph of known types");
        let mut performer = Self {
            composition,
            arrangement,
            control,
            audio,
            clock,
            time,
            coming,
            events: Vec::new(),
            output: StereoBlock::SILENCE,
            faults: Vec::new(),
        };
        for timed in others {
            performer.send(timed);
        }
        performer
    }

    /// Samples per second of the sound.
    #[must_use]
    pub const fn rate(&self) -> Rate {
        self.clock.rate()
    }

    /// Time of the first sample of the next block.
    #[must_use]
    pub const fn time(&self) -> SampleTime {
        self.time
    }

    /// The music, which is [ahead](Self) of the sound. What is changed takes effect at its time.
    #[must_use]
    pub const fn composition(&self) -> &Composition {
        &self.composition
    }

    /// Applies a change from the first block on that the [`composition`](Self::composition) has not
    /// written yet.
    ///
    /// # Errors
    ///
    /// When the change is invalid. Nothing changes then.
    pub fn apply(&mut self, change: impl Into<Change>) -> Result<(), ControlError> {
        self.composition.apply(change)
    }

    /// Ends the music: the next block that is written releases every note and no more begin, so that
    /// the sound rings out.
    pub const fn ring_out(&mut self) {
        self.composition.ring_out();
    }

    /// Produces the next block. Its parts can be read until the next call.
    pub fn render(&mut self) -> &StereoBlock {
        let end = SampleTime(self.time.0 + soundscape_engine::audio::BLOCK as u64);
        let [first, last] = [self.time, end].map(|time| self.clock.sample(time));
        self.keep_ahead(last);
        self.output.silence((last - first) as usize);
        self.audio
            .compute((last - first) as usize, &mut Output(&mut self.output));
        self.find_faults();

        self.events.clear();
        while let Some(timed) = self.coming.pop_front_if(|timed| timed.time < end) {
            self.events.push(timed);
        }
        self.time = end;
        &self.output
    }

    /// The block rendered last.
    #[must_use]
    pub const fn output(&self) -> &StereoBlock {
        &self.output
    }

    /// The events of the block rendered last, in order.
    #[must_use]
    pub fn events(&self) -> &[TimedEvent] {
        &self.events
    }

    /// What went wrong since somebody asked last, in words for a developer. Without a mistake in the
    /// program nothing does: a note or an edit of the graph was refused or came too late, or a node
    /// gave something that is no sound.
    #[must_use = "it is told only once"]
    pub fn take_faults(&mut self) -> Vec<String> {
        std::mem::take(&mut self.faults)
    }

    /// Lets the music be written and sent as far as the core has to know it to compute every sample
    /// before `last`: up to the end of that control step, and for edits one step more.
    fn keep_ahead(&mut self, last: u64) {
        let step = STEP as u64;
        let needed = last.next_multiple_of(step) + step;
        while self.clock.sample(self.composition.time()) < needed {
            write(
                &mut self.composition,
                &mut self.arrangement,
                &mut self.coming,
            );
        }
        while let Some(timed) = self.arrangement.next_before(u64::MAX) {
            self.send(timed);
        }
    }

    fn send(&mut self, timed: TimedMessage) {
        let time = self.clock.time(timed.time);
        let control = &mut self.control;
        let sent = match timed.message {
            Message::Edit(changes) => send_edit(control, Edit::new(changes), time),
            Message::Note(node, action) => told(control.send_note(node, time, action)),
            Message::Value(node, name, value) => {
                told(control.send_value_by_name(node, name, 0, time, &value))
            }
            Message::Curve(node, name, curve) => {
                told(control.send_curve_by_name(node, name, 0, &curve))
            }
            Message::Gain(edge, curve) => told(control.send_gain_curve(edge, &curve)),
            Message::Transport(transport) => told(control.send_transport(transport)),
        };
        if let Err(reason) = sent {
            self.add_fault(format!("At tick {}: {reason}", timed.time.0));
        }
    }

    fn find_faults(&mut self) {
        for condition in self.control.take_conditions() {
            if !matches!(
                condition,
                Condition::EditApplied { .. } | Condition::EditOver { .. }
            ) {
                self.add_fault(format!("Before tick {}: {condition:?}", self.time.0));
            }
        }
    }

    fn add_fault(&mut self, fault: String) {
        if self.faults.len() < MOST_FAULTS {
            self.faults.push(fault);
        }
    }
}

/// Writes the next block of the music.
fn write(
    composition: &mut Composition,
    arrangement: &mut Arrangement,
    coming: &mut VecDeque<TimedEvent>,
) {
    let block = composition.write();
    arrangement.follow(&block);
    coming.extend(block.events);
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

/// Where the core puts the sound.
struct Output<'a>(&'a mut StereoBlock);

impl AudioIo<f32> for Output<'_> {
    fn write(&mut self, _: NodeId, first: usize, sound: Audio<'_, f32>) {
        let [left, right] = sound.channel_array().expect("the sink is in stereo");
        for (channel, sound) in [(&mut self.0.left, left), (&mut self.0.right, right)] {
            channel[first..first + sound.len()].copy_from_slice(sound);
        }
    }
}
