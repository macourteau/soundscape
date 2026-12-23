//! Levels: how control values become gains, wander and glide.

use serde::{Deserialize, Serialize};

use crate::{
    audio::{Gain, SAMPLE_RATE},
    chance::Chance,
    element::Element,
    scenes::LevelRange,
    time::SampleTime,
};

/// Samples between the points a wandering level passes through: 90 seconds.
const WANDER_SLOT: u64 = 90 * SAMPLE_RATE as u64;

/// Share of the remaining distance that a smoothed value covers per block, for a glide of about
/// half a second.
const SMOOTHING: f32 = 0.025;

/// Gain for a level from 0 to 1. The square makes the slider feel even: half is 12 dB down.
pub(super) fn gain(level: f32) -> f32 {
    level * level
}

/// Where in its range the level of an element is at a moment.
///
/// It depends on nothing but the arguments, so it needs no state and replays exactly.
pub(crate) fn wander(range: LevelRange, element: Element, chance: Chance, time: SampleTime) -> f32 {
    let (low, high) = (range.low().fraction(), range.high().fraction());
    let point = |slot| chance.choose(element, slot, "level", 1 << 16) as f32 / 65_535.0;
    let slot = time.0 / WANDER_SLOT;
    let progress = (time.0 % WANDER_SLOT) as f32 / WANDER_SLOT as f32;
    let eased = progress * progress * (3.0 - 2.0 * progress);
    let position = point(slot) + (point(slot + 1) - point(slot)) * eased;
    low + (high - low) * position
}

/// A value that glides to where a control was set, so that no change clicks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Smooth(f32);

impl Smooth {
    pub(super) const fn new(value: f32) -> Self {
        Self(value)
    }

    /// Moves one block closer to `target` and returns the line it follows during that block.
    pub(super) fn towards(&mut self, target: f32) -> Gain {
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
    use crate::scenes::Amount;

    fn range(low: u16, high: u16) -> LevelRange {
        let amount = |value| Amount::try_from(value).expect("a valid amount");
        LevelRange::new(amount(low), amount(high)).expect("a valid range")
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
