#[cfg(test)]
mod scenes;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use soundscape_engine::{
    Composition,
    audio::{BLOCK, Rate, StereoBlock},
    event::TimedEvent,
    mixer::BusId,
    scenes::{Change, ControlError},
    time::SampleTime,
};
use tonemill::{profile::Profile, registry::Registry};

use crate::{
    arrangement::Arrangement,
    clock::Clock,
    graph::{self, Tap},
    own::OwnInstrument,
    player::{Player, STEP},
    quality::Quality,
};

/// Plays a timeline block by block: a [`Composition`] writes the music, and a graph of nodes plays
/// it.
///
/// The composition is always at least a control step ahead of the sound, because the graph has to
/// know early what changes. A step has 128 samples, so that is one block at the rate of the clock and
/// more at lower ones.
#[derive(Debug)]
pub struct Performer {
    composition: Composition,
    player: Player,
    clock: Clock,
    /// The start of the block that is rendered next.
    time: SampleTime,
    /// Those that were written and not rendered yet.
    coming: VecDeque<TimedEvent>,
    /// Those of the block rendered last.
    events: Vec<TimedEvent>,
}

impl Performer {
    /// Goes on with music from silence.
    ///
    /// Its events are exactly those to come. It begins with what is
    /// [in force](soundscape_engine::Playing::events): long notes that are held start again, and an
    /// instrument goes on turning into another one from where it is. Bells, leads and percussion that
    /// began earlier are left out.
    ///
    /// The first blocks are written here. `direct` gets the music before each of them, as in
    /// [`render_with`](Self::render_with).
    ///
    /// # Panics
    ///
    /// If the graph makes no sense, which is a mistake in this crate.
    #[must_use]
    pub fn resume(
        composition: Composition,
        rate: Rate,
        quality: Quality,
        direct: impl FnMut(&mut Composition),
    ) -> Self {
        let profile = quality.profile();
        Self::with_types(composition, rate, &[], graph::types, profile, direct)
    }

    /// The same for files, for somebody who also wants to hear every [`stem`](Self::stem) and the
    /// [`mix`](Self::mix).
    ///
    /// # Panics
    ///
    /// As above.
    #[must_use]
    pub fn with_stems(
        composition: Composition,
        rate: Rate,
        direct: impl FnMut(&mut Composition),
    ) -> Self {
        let taps: Vec<_> = Tap::stems().map(Tap::Stem).chain([Tap::Mix]).collect();
        let profile = Quality::File.profile();
        Self::with_types(composition, rate, &taps, graph::types, profile, direct)
    }

    /// The same with other node types, which know their own instrument by the same description, and
    /// with sound from these places in the graph, in another quality.
    pub(crate) fn with_types(
        mut composition: Composition,
        rate: Rate,
        taps: &[Tap],
        types: impl FnOnce(OwnInstrument) -> Registry<f32>,
        profile: Profile,
        mut direct: impl FnMut(&mut Composition),
    ) -> Self {
        let time = composition.time();
        let clock = Clock::new(time, rate);
        let controls = composition.steering().current(time);
        let chance = composition.chance();
        let playing = composition.playing().without_short_notes().events(time);
        let now = composition.transport();
        let mut arrangement = Arrangement::new(clock, now, chance, &controls, &playing);

        let mut coming = VecDeque::new();
        while clock.sample(composition.time()) < STEP as u64 {
            direct(&mut composition);
            let block = composition.write();
            arrangement.follow(&block);
            coming.extend(block.events);
        }
        Self {
            composition,
            player: Player::new(arrangement, clock, chance, taps, types, profile),
            clock,
            time,
            coming,
            events: Vec::new(),
        }
    }

    /// Samples per second of the sound.
    #[must_use]
    pub const fn rate(&self) -> Rate {
        self.clock.rate()
    }

    /// Samples by which everything that is heard is late: it belongs to the time this much earlier
    /// than the block rendered.
    #[must_use]
    pub fn latency(&self) -> usize {
        self.player.latency()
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

    /// Produces the next block. Its parts can be read until the next call.
    pub fn render(&mut self) -> &StereoBlock {
        self.render_with(|_| {});
        self.output()
    }

    /// The same for somebody who changes the music at moments that are known before. `direct` gets it
    /// before each block that is written, none or several of them.
    pub fn render_with(&mut self, mut direct: impl FnMut(&mut Composition)) {
        let end = self.time + BLOCK as u64;
        while !self.player.knows_enough(self.composition.time(), end) {
            direct(&mut self.composition);
            let block = self.composition.write();
            self.player.follow(&block);
            self.coming.extend(block.events);
        }
        self.player.render(self.time, end);

        self.events.clear();
        while let Some(timed) = self.coming.pop_front_if(|timed| timed.time < end) {
            self.events.push(timed);
        }
        self.time = end;
    }

    /// The block rendered last.
    #[must_use]
    pub fn output(&self) -> &StereoBlock {
        self.player.heard_at(graph::OUT)
    }

    /// What one bus gave to the [`mix`](Self::mix) in the block rendered last. It is silent unless
    /// the performer was made [`with_stems`](Self::with_stems).
    #[must_use]
    pub fn stem(&self, id: BusId) -> &StereoBlock {
        self.heard_at(Tap::Stem(id))
    }

    /// The buses that have a [`stem`](Self::stem). Together they are the mix.
    pub fn stems(&self) -> impl Iterator<Item = BusId> {
        Tap::stems()
    }

    /// The block with the glue, before the master. It is silent unless the performer was made
    /// [`with_stems`](Self::with_stems).
    #[must_use]
    pub fn mix(&self) -> &StereoBlock {
        self.heard_at(Tap::Mix)
    }

    pub(crate) fn heard_at(&self, tap: Tap) -> &StereoBlock {
        self.player.heard_at(tap.sink())
    }

    /// The events of the block rendered last, in order.
    #[must_use]
    pub fn events(&self) -> &[TimedEvent] {
        &self.events
    }

    /// Those that are written and belong to later blocks, in order.
    pub fn coming(&self) -> impl Iterator<Item = &TimedEvent> {
        self.coming.iter()
    }

    /// What went wrong since somebody asked last, in words for a developer. Without a mistake in the
    /// program nothing does: a note or an edit of the graph was refused or came too late, or a node
    /// gave something that is no sound.
    #[must_use = "it is told only once"]
    pub fn take_faults(&mut self) -> Vec<String> {
        self.player.take_faults()
    }
}

impl soundscape_engine::Player for Performer {
    fn render_with(&mut self, direct: impl FnMut(&mut Composition)) {
        self.render_with(direct);
    }

    fn time(&self) -> SampleTime {
        self.time()
    }

    fn rate(&self) -> Rate {
        self.rate()
    }

    fn output(&self) -> &StereoBlock {
        self.output()
    }

    fn output_latency(&self) -> usize {
        self.latency()
    }

    fn stems(&self) -> impl Iterator<Item = BusId> {
        self.stems()
    }

    fn stem(&self, id: BusId) -> &StereoBlock {
        self.stem(id)
    }

    fn stem_latency(&self) -> usize {
        self.latency()
    }

    fn take_faults(&mut self) -> Vec<String> {
        self.take_faults()
    }
}
