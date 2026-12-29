use std::sync::LazyLock;

use crate::{
    audio::{Rate, StereoBlock},
    composition::Composition,
    dsp::WAVES,
    element::Element,
    event::TimedEvent,
    mixer::{BusId, Mixer, wander},
    player::Player,
    playing::Playing,
    scenes::{Change, ControlError, Controls, Moment, Steering},
    time::SampleTime,
    transport::Transport,
};

/// Produces a timeline block by block: a [`Composition`] writes the music, and a mixer plays it.
#[derive(Debug, Clone)]
pub struct Engine {
    composition: Composition,
    mixer: Mixer,
}

impl Engine {
    /// An engine at the start of a timeline.
    #[must_use]
    pub fn new(seed: u32, controls: Controls) -> Self {
        Self::at_rate(seed, controls, Rate::CLOCK)
    }

    /// An engine at the start of a timeline, whose sound has some number of samples per second.
    #[must_use]
    pub fn at_rate(seed: u32, controls: Controls, rate: Rate) -> Self {
        Self::resume(Composition::new(seed, controls), rate)
    }

    /// An engine that goes on with music from silence.
    ///
    /// Its events are exactly those to come, but its instruments and effects hold nothing of what
    /// came before. It begins with what is [in force](Playing::events): long notes that are held
    /// start again, and an instrument goes on turning into another one from where it is. Bells,
    /// leads and percussion that began earlier are left out.
    #[must_use]
    pub fn resume(composition: Composition, rate: Rate) -> Self {
        prepare();
        let time = composition.time();
        let controls = composition.steering().current(time);
        let mut mixer = Mixer::new(composition.chance(), &controls, time, rate);
        let playing = composition.playing().without_short_notes();
        mixer.join(composition.transport(), &playing.events(time), &controls);
        Self { composition, mixer }
    }

    /// An engine that joins this one's music [from silence](Self::resume).
    #[must_use]
    pub fn from_silence(&self) -> Self {
        Self::resume(self.composition.clone(), self.rate())
    }

    /// The music at this moment, without its sound.
    #[must_use]
    pub const fn composition(&self) -> &Composition {
        &self.composition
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
        self.composition.time()
    }

    /// The beat at the end of the block rendered last.
    ///
    /// The tempo is constant within a block, so [`Transport::at`] gives the exact position of
    /// every event in that block.
    #[must_use]
    pub const fn transport(&self) -> Transport {
        self.composition.transport()
    }

    /// What the listener has set, and how far the music has followed.
    #[must_use]
    pub const fn steering(&self) -> &Steering {
        self.composition.steering()
    }

    /// What the music sounds like at the start of the next block. None before the first one.
    #[must_use]
    pub fn moment(&self) -> Option<Moment> {
        self.composition.moment()
    }

    /// Where the level of an element is within its range at the start of the next block, from 0
    /// to 1.
    #[must_use]
    pub fn level(&self, element: Element) -> f32 {
        wander(
            self.steering().current(self.time()).levels[element],
            element,
            self.composition.chance(),
            self.time(),
        )
    }

    /// Applies a change from the next block on.
    ///
    /// # Errors
    ///
    /// When the change is invalid. Nothing changes then.
    pub fn apply(&mut self, change: impl Into<Change>) -> Result<(), ControlError> {
        self.composition.apply(change)
    }

    /// Produces the next block. Its parts can be read until the next call.
    ///
    /// Only the first call allocates memory. That includes the first one after an engine was cloned.
    pub fn render(&mut self) -> &StereoBlock {
        let block = self.composition.write();
        self.mixer
            .render(block.start, block.events, &block.controls);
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
        self.composition.events()
    }

    /// What is in force at the start of the next block.
    #[must_use]
    pub const fn playing(&self) -> &Playing {
        self.composition.playing()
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
}

impl Player for Engine {
    fn render_with(&mut self, mut direct: impl FnMut(&mut Composition)) {
        direct(&mut self.composition);
        self.render();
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
        self.output_latency()
    }

    fn stems(&self) -> impl Iterator<Item = BusId> {
        self.stems()
    }

    fn stem(&self, id: BusId) -> &StereoBlock {
        self.stem(id)
    }

    fn stem_latency(&self) -> usize {
        self.mix_latency()
    }
}

/// Computes what all engines share, which allocates memory. Nothing may do so while playing.
fn prepare() {
    LazyLock::force(&WAVES);
}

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

    #[test]
    fn joining_from_silence_starts_held_notes_again_and_plays_the_same_events() {
        let mut original = part_way();
        // The tempo still glides at the end.
        original
            .apply(ControlChange::Tempo(Tempo::MAX))
            .expect("a valid change");
        let mut joined = original.from_silence();
        assert_eq!(joined.time(), original.time());
        let heard = play(&mut joined, 10 * SECOND);
        assert_eq!(heard, play(&mut original, 10 * SECOND));
        assert_eq!(joined.transport(), original.transport());
        for element in [Element::Noise, Element::Drone, Element::Pads] {
            assert!(joined.stem(BusId::Element(element)).peak() > 1e-3);
        }
    }

    #[test]
    fn joining_during_a_scene_change_starts_at_the_levels_of_that_moment() {
        let element = Element::Noise;
        let mut engine = part_way();
        let off = Amount::try_from(0).expect("a valid amount");
        let range = LevelRange::new(off, off).expect("a valid range");
        let change = Change::Glide(ControlChange::Level { element, range });
        engine.apply(change).expect("a valid change");
        play(&mut engine, 8 * SECOND);
        // The same music, but its level stays where it is.
        let mut steady = engine.clone();
        let range = engine.steering().current(engine.time()).levels[element];
        steady
            .apply(ControlChange::Level { element, range })
            .expect("a valid change");
        let [gliding, steady] = [&engine, &steady].map(|engine| {
            let mut joined = engine.from_silence();
            (0..SECOND / 20).fold(0.0_f32, |peak, _| {
                joined.render();
                peak.max(joined.stem(BusId::Element(element)).peak())
            })
        });
        assert!(
            (0.9..1.1).contains(&(gliding / steady)),
            "{gliding} {steady}"
        );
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
        engine.composition.ring_out();
        // Longer than any chord lasts without the listener's doing.
        let events = play(&mut engine, 30 * SECOND);
        assert_eq!(events.len(), held);
        let release = |e: &TimedEvent| e.time == time && matches!(e.event, Event::NoteOff { .. });
        assert!(events.iter().all(release));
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
