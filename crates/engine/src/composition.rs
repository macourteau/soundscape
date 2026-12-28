//! The music of a timeline, without its sound.

use serde::{Deserialize, Serialize};

use crate::{
    chance::Chance,
    composer::Composer,
    event::TimedEvent,
    playing::Playing,
    scenes::{Change, ControlError, Controls, Moment, Steering},
    time::SampleTime,
    transport::Transport,
};

/// Writes the music of a timeline block by block, for whoever turns it into sound.
///
/// It holds what the listener has set and where the music is, and knows nothing about sound. Its
/// state is therefore small, about 1 KB, and a [`Snapshot`] of it is all that a moment needs to be
/// played again. A sound that begins there gets what is [in force](Self::playing) first.
///
/// [`write`](Self::write) can run ahead of the sound. A change then takes effect in the first block
/// that is not written yet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Composition {
    /// The end of the block written last.
    transport: Transport,
    chance: Chance,
    steering: Steering,
    composer: Composer,
    playing: Playing,
    ringing_out: bool,
    /// Those of the block written last.
    #[serde(skip)]
    events: Vec<TimedEvent>,
}

/// One block of music, with everything that is needed to play it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WrittenBlock<'a> {
    /// The start of the block, with the tempo that it has throughout.
    pub start: Transport,
    /// The controls in force. The levels and effects among them have no events.
    pub controls: Controls,
    /// What happens in the block, in order.
    pub events: &'a [TimedEvent],
}

/// The music at one moment, in the form it is stored in.
///
/// Only the build that took it can restore it: it holds the state as it is, without a version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot(Vec<u8>);

/// A snapshot could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the snapshot is damaged: {0}")]
pub struct SnapshotError(#[from] postcard::Error);

/// More events than happen in one block.
const MOST_EVENTS: usize = 64;

impl Composition {
    /// The start of a timeline.
    #[must_use]
    pub fn new(seed: u32, controls: Controls) -> Self {
        let chance = Chance::new(seed);
        Self {
            transport: Transport::start(controls.tempo),
            chance,
            steering: Steering::new(controls),
            composer: Composer::new(chance),
            playing: Playing::default(),
            ringing_out: false,
            events: Vec::new(),
        }
    }

    /// Ends the music: the next block releases every note and no more begin.
    pub(crate) const fn ring_out(&mut self) {
        self.ringing_out = true;
    }

    /// What all chance in this music follows from.
    pub(crate) const fn chance(&self) -> Chance {
        self.chance
    }

    /// The beat at the end of the block written last.
    #[must_use]
    pub const fn transport(&self) -> Transport {
        self.transport
    }

    /// The start of the next block.
    #[must_use]
    pub const fn time(&self) -> SampleTime {
        self.transport.time()
    }

    /// What the music is like at the start of the next block, from which a [`Course`] sets out. None
    /// before the first one.
    ///
    /// [`Course`]: crate::scenes::Course
    #[must_use]
    pub fn moment(&self) -> Option<Moment> {
        self.playing.harmony().map(|plan| Moment {
            time: self.time(),
            key: plan.key,
            mode: plan.mode,
            chord: plan.chord,
            instruments: self.playing.instruments(),
        })
    }

    /// What is in force at the start of the next block.
    #[must_use]
    pub const fn playing(&self) -> &Playing {
        &self.playing
    }

    /// The events of the block written last.
    pub(crate) fn events(&self) -> &[TimedEvent] {
        &self.events
    }

    /// What the listener has set, and how far the music has followed.
    #[must_use]
    pub const fn steering(&self) -> &Steering {
        &self.steering
    }

    /// Applies a change from the next block on.
    ///
    /// # Errors
    ///
    /// When the change is invalid. Nothing changes then.
    pub fn apply(&mut self, change: impl Into<Change>) -> Result<(), ControlError> {
        self.steering.apply(change.into(), self.time())
    }

    /// Copies the complete state, between blocks.
    ///
    /// # Panics
    ///
    /// Never in practice: the state consists of types that can always be written.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        Snapshot(postcard::to_allocvec(self).expect("the music can always be written"))
    }

    /// Music that goes on exactly as it would have where the snapshot was taken.
    ///
    /// # Errors
    ///
    /// When the snapshot is damaged.
    pub fn restore(snapshot: &Snapshot) -> Result<Self, SnapshotError> {
        Ok(postcard::from_bytes(&snapshot.0)?)
    }

    /// Writes the next block.
    ///
    /// Only the first call allocates memory. That includes the first one after a composition was
    /// restored or cloned.
    pub fn write(&mut self) -> WrittenBlock<'_> {
        self.steering.advance(self.time());
        let controls = self.steering.current(self.time());
        let start = self.transport.steer(controls.tempo);
        self.compose(start, &controls);
        self.transport = start.after_block();
        WrittenBlock {
            start,
            controls,
            events: &self.events,
        }
    }

    /// Writes every block that starts before `end` and adds their events to these.
    pub fn advance(&mut self, end: SampleTime, events: &mut Vec<TimedEvent>) {
        while self.time() < end {
            events.extend_from_slice(self.write().events);
        }
    }

    fn compose(&mut self, now: Transport, controls: &Controls) {
        let time = now.time();
        self.events.clear();
        self.events.reserve(MOST_EVENTS);
        self.playing.make_room();
        if self.ringing_out {
            let releases = self.playing.releases();
            self.events
                .extend(releases.map(|event| TimedEvent { time, event }));
        } else {
            let controls = controls.musical(self.steering.set().course);
            self.composer.compose(now, controls, &mut self.events);
        }
        for timed in &self.events {
            self.playing.follow(timed);
        }
    }
}
