use serde::{Deserialize, Serialize};

use crate::{
    audio::{BLOCK, StereoBlock},
    chance::Chance,
    composer::{Composer, Preview},
    event::TimedEvent,
    mixer::{Mixer, Stem},
    scenes::{ControlChange, ControlError, Controls},
    time::SampleTime,
};

/// Produces a timeline block by block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Engine {
    time: SampleTime,
    controls: Controls,
    composer: Composer,
    mixer: Mixer,
    #[serde(skip)]
    events: Vec<TimedEvent>,
}

impl Engine {
    /// An engine at the start of a timeline.
    #[must_use]
    pub fn new(seed: u32, controls: Controls) -> Self {
        let chance = Chance::new(seed);
        Self {
            time: SampleTime(0),
            controls,
            composer: Composer::new(chance),
            mixer: Mixer::new(chance, &controls),
            events: Vec::new(),
        }
    }

    /// Time of the first sample of the next block.
    #[must_use]
    pub const fn time(&self) -> SampleTime {
        self.time
    }

    /// The controls that the next block will use.
    #[must_use]
    pub const fn controls(&self) -> &Controls {
        &self.controls
    }

    /// Changes one control from the next block on.
    ///
    /// # Errors
    ///
    /// When the change is invalid. Nothing changes then.
    pub fn apply(&mut self, change: ControlChange) -> Result<(), ControlError> {
        self.controls.apply(change)
    }

    /// Produces the next block. Its parts can be read until the next call.
    pub fn render(&mut self) -> &StereoBlock {
        self.events.clear();
        self.composer
            .compose(self.time, self.controls.musical(), &mut self.events);
        self.mixer.render(self.time, &self.events, &self.controls);
        self.time = self.time + BLOCK as u64;
        self.mixer.output()
    }

    /// The block rendered last.
    #[must_use]
    pub const fn output(&self) -> &StereoBlock {
        self.mixer.output()
    }

    /// The events of the block rendered last, in order.
    #[must_use]
    pub fn events(&self) -> &[TimedEvent] {
        &self.events
    }

    /// Shows the events to come, starting with the next block.
    #[must_use]
    pub fn preview(&self) -> Preview {
        Preview::new(self.composer.clone(), self.controls, self.time)
    }

    /// The block rendered last, before the master's effects: the sum of all stems.
    #[must_use]
    pub const fn mix(&self) -> &StereoBlock {
        self.mixer.mix()
    }

    /// One part of [`mix`](Self::mix).
    #[must_use]
    pub fn stem(&self, stem: Stem) -> &StereoBlock {
        self.mixer.stem(stem)
    }

    /// Copies the complete state, between blocks.
    ///
    /// # Panics
    ///
    /// Never in practice: the state consists of types that can always be written.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        Snapshot(postcard::to_allocvec(self).expect("the engine state can always be written"))
    }

    /// Creates an engine that continues exactly where the snapshot was taken.
    ///
    /// # Errors
    ///
    /// When the snapshot is damaged.
    pub fn restore(snapshot: &Snapshot) -> Result<Self, SnapshotError> {
        Ok(postcard::from_bytes(&snapshot.0)?)
    }
}

/// A complete copy of an engine's state at one moment, from which it continues exactly.
///
/// Only the build that took it can restore it: it holds the state as it is, without a version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot(Vec<u8>);

impl Snapshot {
    /// The snapshot in the form it is stored in.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// A snapshot that was stored as bytes.
    #[must_use]
    pub const fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

/// A snapshot could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the snapshot is damaged: {0}")]
pub struct SnapshotError(#[from] postcard::Error);
