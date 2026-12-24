use std::{array, f64::consts::TAU};

use serde::{Deserialize, Serialize};

use super::sum;
use crate::audio::SAMPLE_RATE;

/// Bands of each side.
pub(crate) const BANDS: usize = 4;

/// The bands of the left side, then those of the right.
const LANES: usize = 2 * BANDS;

/// Four narrow band-pass filters for each side of a stereo sound.
///
/// Two resonators in a row make up each band. They can be as narrow as a fraction of a hertz, where
/// noise turns into tones that swell and fade, and their frequency can move while they ring. Eight
/// bands cost about as much as eight sines.
///
/// Noise through a band trembles at rates up to the width of the band, so for a steady sound use
/// widths far below 1 or far above 10 Hz.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Resonators {
    /// Gain at the last sample rendered.
    gain: [f32; LANES],
    first: Stage,
    second: Stage,
}

/// Points on shrinking circles, pushed along by their input.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Stage {
    cos: [f32; LANES],
    sin: [f32; LANES],
}

/// Where the bands of [`Resonators`] lie.
#[derive(Debug, Clone)]
pub(crate) struct Tuning {
    cos: [f32; LANES],
    sin: [f32; LANES],
    /// Share of the input that enters each stage.
    input: [f32; 2],
}

impl Tuning {
    /// Bands at these frequencies, each about `width` hertz wide. White noise keeps its power.
    pub(crate) fn new(hertz: [f64; BANDS], width: f32) -> Self {
        let keep = (-TAU / 2.0 * f64::from(width) / f64::from(SAMPLE_RATE)).exp();
        let turns = hertz.map(|hertz| (TAU * hertz / f64::from(SAMPLE_RATE)).sin_cos());
        let lost = 1.0 - keep * keep;
        let left = (1.0 + keep * keep) / (8.0 * lost.powi(3)) * (1.0 - keep).powi(4);
        Self {
            cos: array::from_fn(|lane| (turns[lane % BANDS].1 * keep) as f32),
            sin: array::from_fn(|lane| (turns[lane % BANDS].0 * keep) as f32),
            input: [(1.0 - keep) / left.sqrt(), 1.0 - keep].map(|share| share as f32),
        }
    }
}

impl Stage {
    #[inline]
    fn step(&mut self, input: &[f32; LANES], tuning: &Tuning, share: f32) {
        for lane in 0..LANES {
            let (cos, sin) = (self.cos[lane], self.sin[lane]);
            self.cos[lane] = cos * tuning.cos[lane] - sin * tuning.sin[lane] + input[lane] * share;
            self.sin[lane] = sin * tuning.cos[lane] + cos * tuning.sin[lane];
        }
    }
}

impl Resonators {
    /// Adds the bands of a stereo input to the output. During the stretch the gains, those of the
    /// left bands and those of the right ones, move in a straight line to new values.
    ///
    /// On its own the compiler makes a slower function of it, which costs all tuned noise about
    /// 0.9 ms per second of sound in WebAssembly. Measure any change.
    #[allow(clippy::inline_always, reason = "see above")]
    #[inline(always)]
    pub(crate) fn render(
        &mut self,
        input: &[[f32; 2]],
        tuning: &Tuning,
        gains: [[f32; BANDS]; 2],
        [left, right]: [&mut [f32]; 2],
    ) {
        let gain: [f32; LANES] = array::from_fn(|lane| gains[lane / BANDS][lane % BANDS]);
        let step: [f32; LANES] =
            array::from_fn(|lane| (gain[lane] - self.gain[lane]) / input.len() as f32);
        for ((input, left), right) in input.iter().zip(left).zip(right) {
            let input = array::from_fn(|lane| input[lane / BANDS]);
            self.first.step(&input, tuning, tuning.input[0]);
            self.second.step(&self.first.cos, tuning, tuning.input[1]);
            let mut heard = [0.0; LANES];
            for lane in 0..LANES {
                self.gain[lane] += step[lane];
                heard[lane] = self.second.cos[lane] * self.gain[lane];
            }
            *left += sum(array::from_fn(|band| heard[band]));
            *right += sum(array::from_fn(|band| heard[BANDS + band]));
        }
        self.gain = gain;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::white;

    /// Mean square of what one band at 1 kHz makes of an input.
    fn power(width: f32, seconds: u64, input: impl Fn(u64) -> f32) -> f64 {
        let mut resonators = Resonators::default();
        let tuning = Tuning::new([1000.0, 1.0, 1.0, 1.0], width);
        let count = seconds * u64::from(SAMPLE_RATE);
        let mut sum = 0.0;
        for time in 0..count {
            let (mut left, mut right) = ([0.0], [0.0]);
            let input = [[input(time), 0.0]];
            resonators.render(
                &input,
                &tuning,
                [[1.0, 0.0, 0.0, 0.0]; 2],
                [&mut left, &mut right],
            );
            assert!(right[0].abs() <= 0.0, "the sides are separate");
            sum += f64::from(left[0]).powi(2);
        }
        sum / count as f64
    }

    #[test]
    fn white_noise_keeps_its_power_at_any_width() {
        for width in [20.0, 200.0] {
            let power = power(width, 10, |time| white(9, time)[0]) * 3.0;
            assert!((0.8..1.25).contains(&power), "{width}: {power}");
        }
    }

    #[test]
    fn passes_only_its_band() {
        let sine = |hertz: f64| {
            move |time| (TAU * hertz * time as f64 / f64::from(SAMPLE_RATE)).sin() as f32
        };
        let inside = power(20.0, 1, sine(1000.0));
        let edge = power(20.0, 1, sine(1006.4)) / inside;
        assert!((0.4..0.6).contains(&edge), "{edge}");
        assert!(power(20.0, 1, sine(1200.0)) / inside < 1e-4);
    }
}
