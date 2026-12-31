//! The music of a timeline, without its sound.

use serde::{Deserialize, Serialize};

use crate::{
    chance::Chance,
    composer::Composer,
    element::Element,
    event::TimedEvent,
    mixer::wander,
    playing::Playing,
    scenes::{Change, ControlError, Controls, Moment, Steering},
    time::SampleTime,
    transport::Transport,
};

/// Writes the music of a timeline block by block, for whoever turns it into sound.
///
/// It holds what the listener has set and where the music is, and knows nothing about sound. Its
/// state is therefore small, about 1 KB when it is stored, and a copy of it is all that a moment
/// needs to be played again. A sound that begins there gets what is [in force](Self::playing) first.
/// Only the same build can read a stored one: it is the state as it is, without a version.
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
    pub const fn ring_out(&mut self) {
        self.ringing_out = true;
    }

    /// What all chance in this music follows from.
    #[must_use]
    pub const fn chance(&self) -> Chance {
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

    /// Where the level of an element is within its range at the start of the next block, from 0
    /// to 1.
    #[must_use]
    pub fn level(&self, element: Element) -> f32 {
        let time = self.time();
        let range = self.steering.current(time).levels[element];
        wander(range, element, self.chance, time)
    }

    /// What is in force at the start of the next block.
    #[must_use]
    pub const fn playing(&self) -> &Playing {
        &self.playing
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

    /// Writes the next block.
    ///
    /// Only the first call allocates memory. That includes the first one after a composition was
    /// read or cloned.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::{BLOCK, SAMPLE_RATE},
        element::Element,
        event::Event,
        scenes::{Amount, ControlChange, LevelRange, Scene},
    };

    const SECOND: usize = SAMPLE_RATE as usize / BLOCK;

    fn begin() -> Composition {
        Composition::new(5, Scene::Everyday.controls())
    }

    fn write(music: &mut Composition, seconds: usize) -> Vec<TimedEvent> {
        let mut events = Vec::new();
        for _ in 0..seconds * SECOND {
            events.extend_from_slice(music.write().events);
        }
        events
    }

    #[test]
    fn every_note_is_released_once_when_the_music_rings_out() {
        let mut music = begin();
        write(&mut music, 25);
        let (time, held) = (music.time(), music.playing().releases().count());
        assert!(held > 0);
        music.ring_out();
        // Longer than any chord lasts without the listener's doing.
        let events = write(&mut music, 30);
        assert_eq!(events.len(), held);
        let release = |e: &TimedEvent| e.time == time && matches!(e.event, Event::NoteOff { .. });
        assert!(events.iter().all(release));
    }

    #[test]
    fn level_wanders_within_its_range_and_glides_with_a_scene_change() {
        let noise = Element::Noise;
        let mut music = begin();
        write(&mut music, 25);
        let range = music.steering().set().controls.levels[noise];
        let [low, high] = [range.low(), range.high()].map(Amount::fraction);
        assert!((low..=high).contains(&music.level(noise)));

        let most = Amount::try_from(1000).expect("a valid amount");
        let loud = LevelRange::new(most, most).expect("a valid range");
        let change = ControlChange::Level {
            element: noise,
            range: loud,
        };
        let before = music.level(noise);
        music.apply(Change::Glide(change)).expect("a valid change");
        assert!((music.level(noise) - before).abs() < 0.01);
        write(&mut music, 12);
        assert!((high..0.95).contains(&music.level(noise)));
        write(&mut music, 14);
        assert!((music.level(noise) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn moment_describes_what_is_heard() {
        let mut music = begin();
        assert_eq!(music.moment(), None);
        let events = write(&mut music, 50);
        let moment = music.moment().expect("the music has begun");
        assert_eq!(moment.time, music.time());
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
