use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::{
    audio::{Rate, StereoBlock},
    chance::Chance,
    composer::{Composer, Preview},
    dsp::WAVES,
    element::Element,
    event::TimedEvent,
    mixer::{BusId, Mixer, wander},
    playing::Playing,
    scenes::{Change, ControlError, Controls, Moment, Steering},
    time::SampleTime,
    transport::Transport,
};

/// Produces a timeline block by block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Engine {
    /// The end of the block rendered last.
    transport: Transport,
    chance: Chance,
    steering: Steering,
    composer: Composer,
    mixer: Mixer,
    playing: Playing,
    /// What the next block starts with, in an engine that joins the music part way.
    opening: Option<Playing>,
    ringing_out: bool,
    #[serde(skip)]
    events: Vec<TimedEvent>,
}

/// More events than happen in one block.
const MOST_EVENTS: usize = 64;

impl Engine {
    /// An engine at the start of a timeline.
    #[must_use]
    pub fn new(seed: u32, controls: Controls) -> Self {
        Self::at_rate(seed, controls, Rate::CLOCK)
    }

    /// An engine at the start of a timeline, whose sound has some number of samples per second.
    #[must_use]
    pub fn at_rate(seed: u32, controls: Controls, rate: Rate) -> Self {
        prepare();
        let chance = Chance::new(seed);
        Self {
            transport: Transport::start(controls.tempo),
            chance,
            steering: Steering::new(controls),
            composer: Composer::new(chance),
            mixer: Mixer::new(chance, &controls, SampleTime(0), rate),
            playing: Playing::default(),
            opening: None,
            ringing_out: false,
            events: Vec::new(),
        }
    }

    /// An engine that joins the music at this moment from silence.
    ///
    /// It plays the same notes from here on, but its instruments and effects hold nothing of what
    /// came before. Long notes that are held start again with the next block; bells, leads and
    /// percussion that began earlier are left out.
    #[must_use]
    pub fn from_silence(&self) -> Self {
        Self {
            mixer: Mixer::new(
                self.chance,
                &self.steering.current(self.time()),
                self.time(),
                self.rate(),
            ),
            playing: Playing::default(),
            opening: Some(self.playing().clone().without_short_notes()),
            ..self.clone()
        }
    }

    /// Ends the music: the next block releases every note and no more begin, so that the sound
    /// rings out.
    pub const fn ring_out(&mut self) {
        self.ringing_out = true;
    }

    /// Samples per second of the sound.
    #[must_use]
    pub const fn rate(&self) -> Rate {
        self.mixer.rate()
    }

    /// Takes the glue away, to compare.
    #[cfg(test)]
    pub(crate) fn without_glue(mut self) -> Self {
        self.mixer.remove_glue();
        self
    }

    #[cfg(test)]
    pub(crate) const fn mixer(&self) -> &Mixer {
        &self.mixer
    }

    /// Time of the first sample of the next block.
    #[must_use]
    pub const fn time(&self) -> SampleTime {
        self.transport.time()
    }

    /// The beat at the end of the block rendered last.
    ///
    /// The tempo is constant within a block, so [`Transport::at`] gives the exact position of
    /// every event in that block.
    #[must_use]
    pub const fn transport(&self) -> Transport {
        self.transport
    }

    /// What the listener has set, and how far the music has followed.
    #[must_use]
    pub const fn steering(&self) -> &Steering {
        &self.steering
    }

    /// What the music sounds like at the start of the next block. None before the first one.
    #[must_use]
    pub fn moment(&self) -> Option<Moment> {
        let playing = self.playing();
        playing.harmony().map(|plan| Moment {
            time: self.time(),
            key: plan.key,
            mode: plan.mode,
            chord: plan.chord,
            instruments: playing.instruments(),
        })
    }

    /// Where the level of an element is within its range at the start of the next block, from 0
    /// to 1.
    #[must_use]
    pub fn level(&self, element: Element) -> f32 {
        wander(
            self.steering.current(self.time()).levels[element],
            element,
            self.chance,
            self.time(),
        )
    }

    /// Applies a change from the next block on.
    ///
    /// # Errors
    ///
    /// When the change is invalid. Nothing changes then.
    pub fn apply(&mut self, change: impl Into<Change>) -> Result<(), ControlError> {
        self.steering.apply(change.into(), self.time())
    }

    /// Produces the next block. Its parts can be read until the next call.
    ///
    /// Only the first call allocates memory. That includes the first one after an engine was
    /// restored or cloned.
    pub fn render(&mut self) -> &StereoBlock {
        let (now, controls) = self.write();
        self.mixer.render(now, &self.events, &controls);
        self.mixer.output()
    }

    /// Writes the next block without any sound: its events, and what a mixer needs beside them.
    pub(crate) fn write(&mut self) -> (Transport, Controls) {
        self.steering.advance(self.time());
        let controls = self.steering.current(self.time());
        let now = self.transport.steer(controls.tempo);
        self.compose(now, &controls);
        self.transport = now.after_block();
        (now, controls)
    }

    fn compose(&mut self, now: Transport, controls: &Controls) {
        let time = now.time();
        let at_once = |event| TimedEvent { time, event };
        self.events.clear();
        self.events.reserve(MOST_EVENTS);
        self.playing.make_room();
        if let Some(opening) = self.opening.take() {
            self.events
                .extend(opening.events().into_iter().map(at_once));
        }
        if self.ringing_out {
            self.events.extend(self.playing.releases().map(at_once));
        } else {
            let controls = controls.musical(self.steering.set().course);
            self.composer.compose(now, controls, &mut self.events);
        }
        // The composer also releases notes that this engine left out.
        self.events
            .retain(|timed| self.playing.follow(&timed.event));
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
        Preview::new(self.composer.clone(), self.steering.clone(), self.transport)
    }

    /// What is in force at the start of the next block.
    #[must_use]
    pub const fn playing(&self) -> &Playing {
        match &self.opening {
            Some(opening) => opening,
            None => &self.playing,
        }
    }

    /// Samples by which [`output`](Self::output) is late against the events, because effects look
    /// ahead.
    #[must_use]
    pub const fn output_latency(&self) -> usize {
        self.mixer.output_latency()
    }

    /// Samples by which [`mix`](Self::mix) and the stems are late.
    #[must_use]
    pub const fn mix_latency(&self) -> usize {
        self.mixer.mix_latency()
    }

    /// The block rendered last, before the master's effects: the sum of all stems.
    #[must_use]
    pub const fn mix(&self) -> &StereoBlock {
        self.mixer.mix()
    }

    /// The parts that add up to [`mix`](Self::mix).
    pub fn stems(&self) -> impl Iterator<Item = BusId> {
        self.mixer.stems()
    }

    /// The block rendered last, of one part.
    #[must_use]
    pub fn stem(&self, id: BusId) -> &StereoBlock {
        self.mixer.stem(id)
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
        prepare();
        Ok(postcard::from_bytes(&snapshot.0)?)
    }
}

/// Computes what all engines share, which allocates memory. Nothing may do so while playing.
fn prepare() {
    LazyLock::force(&WAVES);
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

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use super::*;
    use crate::{
        audio::{BLOCK, SAMPLE_RATE},
        element::Element,
        event::Event,
        scenes::{Amount, Change, ControlChange, LevelRange, Scene},
        time::Tempo,
    };

    const SECOND: usize = SAMPLE_RATE as usize / BLOCK;

    /// An engine in the middle of the music.
    fn part_way() -> Engine {
        static PART_WAY: LazyLock<Engine> = LazyLock::new(|| {
            let mut engine = Engine::new(5, Scene::Everyday.controls());
            play(&mut engine, 25 * SECOND);
            engine
        });
        PART_WAY.clone()
    }

    fn play(engine: &mut Engine, blocks: usize) -> Vec<TimedEvent> {
        let mut events = Vec::new();
        for _ in 0..blocks {
            engine.render();
            events.extend_from_slice(engine.events());
        }
        events
    }

    fn starts(events: &[TimedEvent]) -> Vec<TimedEvent> {
        let start = |timed: &&TimedEvent| matches!(timed.event, Event::NoteOn(_));
        events.iter().filter(start).copied().collect()
    }

    #[test]
    fn joining_from_silence_opens_with_what_is_held_and_plays_the_same_notes() {
        let mut original = part_way();
        let mut joined = original.from_silence();
        assert_eq!(joined.time(), original.time());
        let opening = joined.playing().events();
        assert!(opening.iter().any(|e| matches!(e, Event::NoteOn(_))));

        // The tempo still glides at the end.
        for engine in [&mut original, &mut joined] {
            let change = ControlChange::Tempo(Tempo::MAX);
            engine.apply(change).expect("a valid change");
        }
        let expected = starts(&play(&mut original, 10 * SECOND));
        let heard = play(&mut joined, 10 * SECOND);
        assert_eq!(joined.transport(), original.transport());
        let (first, rest) = heard.split_at(opening.len());
        assert!(first.iter().all(|timed| timed.time.0 == 25 * 48_000));
        assert_eq!(first.iter().map(|e| e.event).collect::<Vec<_>>(), opening);
        assert_eq!(starts(rest), expected);
    }

    #[test]
    fn joining_from_silence_leaves_earlier_reverb_behind() {
        let mut original = part_way();
        let mut joined = original.from_silence();
        original.render();
        joined.render();
        assert!(original.stem(BusId::Reverb).peak() > 1e-3);
        assert!(joined.stem(BusId::Reverb).peak() <= 0.0);
    }

    #[test]
    fn every_note_is_released_once_when_the_music_rings_out() {
        let mut engine = part_way().from_silence();
        engine.render();
        let (time, held) = (engine.time(), engine.playing().releases().count());
        assert!(held > 0);
        engine.ring_out();
        // Longer than any chord lasts without the listener's doing.
        let events = play(&mut engine, 30 * SECOND);
        assert_eq!(events.len(), held);
        let release = |e: &TimedEvent| e.time == time && matches!(e.event, Event::NoteOff { .. });
        assert!(events.iter().all(release));
    }

    #[test]
    fn snapshot_keeps_a_pending_opening_and_an_ending() {
        let mut engine = part_way().from_silence();
        for _ in 0..2 {
            let mut restored = Engine::restore(&engine.snapshot()).expect("a readable snapshot");
            assert_eq!(play(&mut restored, SECOND), play(&mut engine, SECOND));
            assert_eq!(restored.output(), engine.output());
            engine.ring_out();
        }
    }

    #[test]
    fn level_wanders_within_its_range_and_glides_with_a_scene_change() {
        let noise = Element::Noise;
        let mut engine = part_way();
        let range = engine.steering().set().controls.levels[noise];
        let [low, high] = [range.low(), range.high()].map(Amount::fraction);
        assert!((low..=high).contains(&engine.level(noise)));

        let most = Amount::try_from(1000).expect("a valid amount");
        let loud = LevelRange::new(most, most).expect("a valid range");
        let change = ControlChange::Level {
            element: noise,
            range: loud,
        };
        let before = engine.level(noise);
        engine.apply(Change::Glide(change)).expect("a valid change");
        assert!((engine.level(noise) - before).abs() < 0.01);
        play(&mut engine, 12 * SECOND);
        assert!((high..0.95).contains(&engine.level(noise)));
        play(&mut engine, 14 * SECOND);
        assert!((engine.level(noise) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn moment_describes_what_is_heard() {
        assert_eq!(Engine::new(5, Scene::Everyday.controls()).moment(), None);
        let mut engine = Engine::new(5, Scene::Everyday.controls());
        let events = play(&mut engine, 50 * SECOND);
        let moment = engine.moment().expect("the music has begun");
        assert_eq!(moment.time, engine.time());
        let plans = events.iter().filter_map(|timed| match timed.event {
            Event::Harmony(plan) => Some(plan),
            _ => None,
        });
        let plans: Vec<_> = plans.collect();
        let [first, .., plan] = plans[..] else {
            panic!("the chord has not changed");
        };
        assert_ne!(first.chord, plan.chord);
        assert_eq!((moment.key, moment.mode), (plan.key, plan.mode));
        assert_eq!(moment.chord, plan.chord);
        // Nothing has changed its instrument in so short a time.
        let instruments = events.iter().filter_map(|timed| match timed.event {
            Event::Instrument { instrument, .. } => Some(instrument),
            _ => None,
        });
        assert_eq!(moment.instruments, instruments.collect());
        assert_eq!(moment.instruments.iter().count(), 7);
    }
}
