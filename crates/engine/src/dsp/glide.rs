use std::f32::consts::E;

use serde::{Deserialize, Serialize};

use crate::audio::{SAMPLE_RATE, flush};

/// Time constants needed to cover 99% of the way.
const TO_99: f32 = 6.64;

/// A value that moves to its target with a gentle start and end, and never beyond it when it
/// starts at rest.
///
/// It follows the exact curve of a critically damped spring, so it does not matter how the time is
/// divided. One exponential for each call.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub struct Glide {
    value: f32,
    /// Change per tick.
    speed: f32,
}

impl Glide {
    /// A value at rest.
    #[must_use]
    pub const fn at(value: f32) -> Self {
        Self { value, speed: 0.0 }
    }

    /// Where it is.
    #[must_use]
    pub const fn value(self) -> f32 {
        self.value
    }

    /// Pushes a value that then moves [`towards`](Self::towards) its target in the same `seconds`.
    /// From rest, it gets this far from there, and has made most of the way back after half of them.
    pub(crate) fn push(&mut self, distance: f32, seconds: f32) {
        let rate = TO_99 / (seconds * SAMPLE_RATE as f32);
        self.speed += E * distance * rate;
    }

    /// Changes the present speed, all but a share of it, to that of an even fall. With
    /// [`towards`](Self::towards) and the same `seconds`, the value then loses the same ratio of its
    /// distance in every stretch of time, from now on.
    pub(crate) fn fall(&mut self, target: f32, seconds: f32, kept: f32) {
        let rate = TO_99 / (seconds * SAMPLE_RATE as f32);
        let even = (target - self.value) * rate;
        self.speed = even + (self.speed - even) * kept;
    }

    /// Moves on by some ticks, at a pace that covers 99% of any distance in `seconds`.
    pub fn towards(&mut self, target: f32, seconds: f32, ticks: usize) -> f32 {
        let rate = TO_99 / (seconds * SAMPLE_RATE as f32);
        let time = ticks as f32;
        let distance = self.value - target;
        let push = self.speed + distance * rate;
        let fade = (-rate * time).exp();
        self.value = target + flush((distance + push * time) * fade);
        self.speed = flush((self.speed - push * rate * time) * fade);
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_the_distance_in_time_without_overshoot() {
        let mut glide = Glide::default();
        let step = SAMPLE_RATE as usize / 100;
        let path: Vec<_> = (0..200).map(|_| glide.towards(1.0, 1.0, step)).collect();
        assert!(path[4] < 0.05, "a gentle start: {}", path[4]);
        assert!((path[99] - 0.99).abs() < 1e-3, "{}", path[99]);
        assert!(path.is_sorted() && path[199] <= 1.0);
    }

    #[test]
    fn pushed_from_rest_it_goes_as_far_as_it_should_and_comes_back() {
        let mut glide = Glide::default();
        glide.push(0.8, 0.5);
        let step = SAMPLE_RATE as usize / 1000;
        let path: Vec<_> = (0..500).map(|_| glide.towards(0.0, 0.5, step)).collect();
        let highest = path.iter().copied().fold(0.0, f32::max);
        assert!((highest - 0.8).abs() < 1e-3, "{highest}");
        assert!(path[250] < 0.3 && path[499] < 0.02, "{}", path[499]);
    }

    #[test]
    fn dividing_the_time_changes_nothing() {
        let (mut whole, mut parts) = (Glide::default(), Glide::default());
        for _ in 0..100 {
            parts.towards(1.0, 0.2, 37);
        }
        assert!((whole.towards(1.0, 0.2, 3700) - parts.value).abs() < 1e-5);
    }
}
