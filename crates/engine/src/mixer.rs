//! What decides how loud every bus is, for whoever mixes the sound.

use serde::{Deserialize, Serialize};

pub use crate::dsp::Glide;
use crate::{
    audio::{Gain, SAMPLE_RATE},
    chance::Chance,
    echo::ShortEcho,
    element::{Element, PerElement},
    scenes::{Controls, LevelRange},
    time::SampleTime,
};

/// Seconds in which the sends move to another short echo.
pub const ECHO_FADE: f32 = 20.0;

/// Samples between the points a wandering level passes through: 90 seconds.
const WANDER_SLOT: u64 = 90 * SAMPLE_RATE as u64;

/// Share of the remaining distance that a smoothed value covers per block, for a glide of about
/// half a second.
const SMOOTHING: f32 = 0.025;

/// A place where sound is added up, processed and passed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BusId {
    /// What the tracks of one element play.
    Element(Element),
    /// The shared reverb.
    Reverb,
    /// The shared echo, with repeats on the beat.
    Echo,
    /// The shared echo whose repeats alternate between left and right.
    PingPongEcho,
    /// The shared echo that repeats single phrases bars later.
    LongEcho,
}

impl BusId {
    /// Every bus.
    pub fn all() -> impl Iterator<Item = Self> {
        let elements = Element::ALL.into_iter().map(Self::Element);
        elements.chain([Self::Reverb, Self::Echo, Self::PingPongEcho, Self::LongEcho])
    }
}

/// Gain for a level from 0 to 1. The square makes the slider feel even: half is 12 dB down.
fn gain(level: f32) -> f32 {
    level * level
}

/// How much of what tracks send goes to the ping-pong echo once this one is in use.
#[must_use]
pub const fn ping_pong(echo: ShortEcho) -> f32 {
    match echo {
        ShortEcho::Steady => 0.0,
        ShortEcho::PingPong => 1.0,
    }
}

/// Gain of a bus at one moment.
#[must_use]
pub fn level_of(id: BusId, controls: &Controls, chance: Chance, time: SampleTime) -> f32 {
    match id {
        BusId::Element(element) => gain(wander(controls.levels[element], element, chance, time)),
        BusId::Reverb => controls.reverb.fraction(),
        BusId::Echo | BusId::PingPongEcho | BusId::LongEcho => {
            echo_return(controls.echo.fraction())
        }
    }
}

/// Gain of the return of an echo. It rises quickly, because other sounds would cover the repeats,
/// and flattens, so that none comes back louder than its note.
fn echo_return(control: f32) -> f32 {
    1.2 * (1.0 - (1.0 - control).powi(3))
}

/// Elements at their maximum that fit below the ceiling of the master together. The built-in scenes
/// have as much power as 0.7 to 1.5 of them.
const FITTING: f32 = 2.0;

/// Gain for the whole mix that makes room when many sliders are far up, so that the limiter has
/// nothing to do.
///
/// All elements are about equally loud at the same level, so the power of the mix follows from the
/// sliders alone. The music itself does not move this gain. It takes back three quarters of the
/// decibels above what fits: a slider that goes up always makes the mix louder, and changes the
/// other elements by 1.3 dB at most. Together with the glue it is 1.6 dB, or up to 2.4 dB for a few
/// seconds.
#[must_use]
pub fn room(levels: &PerElement<LevelRange>) -> f32 {
    const SHARE: f32 = 0.75;
    // The highest that a wandering level gets, so that this gain does not wander as well.
    let power = |(_, range): (_, &LevelRange)| gain(range.high().fraction()).powi(2);
    let playing: f32 = levels.iter().map(power).sum();
    (FITTING / playing.max(FITTING)).powf(SHARE / 2.0)
}

/// Where in its range the level of an element is at a moment.
///
/// It depends on nothing but the arguments, so it needs no state and replays exactly.
pub(crate) fn wander(range: LevelRange, element: Element, chance: Chance, time: SampleTime) -> f32 {
    let (low, high) = (range.low().fraction(), range.high().fraction());
    let position = chance.wander(element, "level", WANDER_SLOT, time);
    low + (high - low) * position
}

/// A value that glides to where a control was set, so that no change clicks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Smooth(f32);

impl Smooth {
    /// A value at rest.
    #[must_use]
    pub const fn new(value: f32) -> Self {
        Self(value)
    }

    /// Moves one block closer to `target` and returns the line it follows during that block.
    pub fn towards(&mut self, target: f32) -> Gain {
        let from = self.0;
        let distance = target - from;
        self.0 = if distance.abs() < 1e-5 {
            target
        } else {
            from + distance * SMOOTHING
        };
        Gain { from, to: self.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenes::{Amount, Scene};

    fn range(low: u16, high: u16) -> LevelRange {
        let amount = |value| Amount::try_from(value).expect("a valid amount");
        LevelRange::new(amount(low), amount(high)).expect("a valid range")
    }

    #[test]
    fn many_loud_elements_make_room_and_no_scene_needs_it() {
        let decibels = |factor: f32| 20.0 * factor.log10();
        let at = |levels: &PerElement<LevelRange>| decibels(room(levels));
        for scene in Scene::ALL {
            assert!(at(&scene.controls().levels) >= 0.0, "{scene:?}");
        }
        let all = at(&PerElement::from_fn(|_| range(1000, 1000)));
        assert!((-5.0..-4.0).contains(&all), "{all}");

        // From wherever the other sliders are, one of them hardly moves them, and the mix gets
        // louder.
        for others in (0..=1000).step_by(50) {
            let with = |level| {
                PerElement::from_fn(|element| match element {
                    Element::Bells => range(level, level),
                    _ => range(others, others),
                })
            };
            let power = |levels: &PerElement<LevelRange>| {
                let each = levels
                    .iter()
                    .map(|(_, r)| gain(r.high().fraction()).powi(2));
                10.0 * (room(levels).powi(2) * each.sum::<f32>()).max(1e-9).log10()
            };
            let moved = at(&with(0)) - at(&with(1000));
            assert!((0.0..1.33).contains(&moved), "{others}: {moved}");
            let loudness = (0..=1000).step_by(100).map(|level| power(&with(level)));
            assert!(loudness.is_sorted(), "{others}");
        }
    }

    #[test]
    fn there_is_room_for_the_loudest_that_wandering_levels_get() {
        let at = |low| room(&PerElement::from_fn(|_| range(low, 1000)));
        assert!(at(0) < 0.7);
        assert_eq!(at(0).to_bits(), at(1000).to_bits());
    }

    #[test]
    fn wandering_level_uses_its_range_without_jumps() {
        let level = |second: u64| {
            let time = SampleTime(second * u64::from(SAMPLE_RATE));
            wander(range(200, 800), Element::Pads, Chance::new(3), time)
        };
        let levels: Vec<_> = (0..7200).map(level).collect();
        assert!(levels.iter().all(|level| (0.2..=0.8).contains(level)));
        assert!(levels.iter().any(|&level| level < 0.35));
        assert!(levels.iter().any(|&level| level > 0.65));
        assert!(levels.windows(2).all(|w| (w[1] - w[0]).abs() < 0.02));
    }

    #[test]
    fn fixed_level_does_not_wander() {
        let level = wander(
            range(600, 600),
            Element::Pads,
            Chance::new(3),
            SampleTime(5_000_000),
        );
        assert!((level - 0.6).abs() < f32::EPSILON);
    }

    #[test]
    fn smoothing_is_gradual_and_arrives() {
        let mut level = Smooth::new(1.0);
        let first = level.towards(0.0);
        assert!((first.from - 1.0).abs() < f32::EPSILON);
        assert!(first.to > 0.9);
        let blocks = 2 * SAMPLE_RATE as usize / crate::audio::BLOCK;
        let last = (0..blocks).map(|_| level.towards(0.0)).last();
        assert_eq!(last, Some(Gain::constant(0.0)));
    }
}
