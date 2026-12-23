use std::{array, f64::consts::TAU};

use serde::{Deserialize, Serialize};

use super::sum;
use crate::audio::SAMPLE_RATE;

/// Sines computed side by side.
pub(crate) const LANES: usize = 8;

/// Gains below this are not computed. It is 120 dB below full scale.
const INAUDIBLE: f32 = 1e-6;

/// Eight pairs of sines, one of each pair for either side of a stereo sound, with a gain for each
/// pair.
///
/// They run as points on a circle, which need no trigonometry to move on. Their pitch is exact for
/// hours. Eight pairs cost about 0.25 ms per second of sound in WebAssembly.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct SinePairs {
    /// Gain at the last sample rendered.
    gain: [f32; LANES],
    sides: [Sines; 2],
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Sines {
    cos: [f64; LANES],
    sin: [f64; LANES],
    /// The turn made with each sample.
    turn_cos: [f64; LANES],
    turn_sin: [f64; LANES],
}

impl SinePairs {
    /// Sets the frequencies of one pair. It goes on from its present position.
    pub(crate) fn tune(&mut self, lane: usize, hertz: [f64; 2]) {
        for (sines, hertz) in self.sides.iter_mut().zip(hertz) {
            let (sin, cos) = (TAU * hertz / f64::from(SAMPLE_RATE)).sin_cos();
            sines.turn_cos[lane] = cos;
            sines.turn_sin[lane] = sin;
        }
    }

    /// Sets the positions of one pair in its cycle, from 0 to 1. A pair that was never placed is
    /// silent.
    pub(crate) fn place(&mut self, lane: usize, phases: [f64; 2]) {
        for (sines, phase) in self.sides.iter_mut().zip(phases) {
            (sines.sin[lane], sines.cos[lane]) = (TAU * phase).sin_cos();
        }
    }

    /// Adds the next samples to both sides, which have the same length. Meanwhile the gains move in
    /// a straight line to new values.
    pub(crate) fn render(&mut self, gain: [f32; LANES], sides: [&mut [f32]; 2]) {
        let samples = sides[0].len();
        let from = std::mem::replace(&mut self.gain, gain);
        if from.iter().chain(&gain).any(|&gain| gain > INAUDIBLE) {
            let step = array::from_fn(|lane| (gain[lane] - from[lane]) / samples as f32);
            let [left, right] = self.sides.each_ref().map(Points::new);
            Points::add(&left, &right, from, step, sides);
        }
        for sines in &mut self.sides {
            sines.skip(samples);
        }
    }
}

impl Sines {
    /// Moves on by some samples: multiplies by that power of the turn.
    fn skip(&mut self, samples: usize) {
        let mut turn = (self.turn_cos, self.turn_sin);
        let mut left = samples;
        while left > 0 {
            if left & 1 == 1 {
                (self.cos, self.sin) = multiply((self.cos, self.sin), turn);
            }
            turn = multiply(turn, turn);
            left >>= 1;
        }
    }
}

/// The points of [`Sines`] while a stretch of samples is computed.
///
/// Single precision is enough here because each stretch starts from the exact position.
#[derive(Clone)]
struct Points {
    cos: [f32; LANES],
    sin: [f32; LANES],
    turn_cos: [f32; LANES],
    turn_sin: [f32; LANES],
}

impl Points {
    fn new(sines: &Sines) -> Self {
        let single = |values: [f64; LANES]| values.map(|value| value as f32);
        Self {
            cos: single(sines.cos),
            sin: single(sines.sin),
            turn_cos: single(sines.turn_cos),
            turn_sin: single(sines.turn_sin),
        }
    }

    /// Adds the sines of both sides, with gains that start at `gain` and change by `step`.
    ///
    /// Whether the compiler finds the vector instructions here, which double the speed, depends on
    /// what is inlined and on taking the sides one by one. Measure any change.
    #[inline(never)]
    fn add(
        left: &Self,
        right: &Self,
        mut gain: [f32; LANES],
        step: [f32; LANES],
        [out_left, out_right]: [&mut [f32]; 2],
    ) {
        let (mut left, mut right) = (left.clone(), right.clone());
        for (out_left, out_right) in out_left.iter_mut().zip(out_right) {
            for lane in 0..LANES {
                gain[lane] += step[lane];
            }
            *out_left += left.next(&gain);
            *out_right += right.next(&gain);
        }
    }

    /// The next sample of all sines together.
    #[allow(clippy::inline_always, reason = "see `add`")]
    #[inline(always)]
    fn next(&mut self, gain: &[f32; LANES]) -> f32 {
        let mut heard = [0.0; LANES];
        for lane in 0..LANES {
            let (cos, sin) = (self.cos[lane], self.sin[lane]);
            heard[lane] = sin * gain[lane];
            self.cos[lane] = cos * self.turn_cos[lane] - sin * self.turn_sin[lane];
            self.sin[lane] = sin * self.turn_cos[lane] + cos * self.turn_sin[lane];
        }
        sum(array::from_fn(|lane| heard[lane] + heard[lane + LANES / 2]))
    }
}

/// Points or turns in rows of cosines and sines.
type Turns = ([f64; LANES], [f64; LANES]);

/// Turns one by the other.
fn multiply(a: Turns, b: Turns) -> Turns {
    (
        array::from_fn(|lane| a.0[lane] * b.0[lane] - a.1[lane] * b.1[lane]),
        array::from_fn(|lane| a.1[lane] * b.0[lane] + a.0[lane] * b.1[lane]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_exact_sine_however_time_is_divided() {
        const HERTZ: [f64; 2] = [440.3, 7001.7];
        let mut pairs = SinePairs::default();
        pairs.tune(5, HERTZ);
        pairs.place(5, [0.25, 0.0]);
        let gain = array::from_fn(|lane| if lane == 5 { 0.5 } else { 0.0 });
        // The gains arrive at their value during the first stretch.
        pairs.render(gain, [&mut [0.0; 100], &mut [0.0; 100]]);
        let mut time = 100;
        for stretch in [1, 128, 37, 90].into_iter().cycle().take(4000) {
            let mut sides = [[0.0; 128]; 2];
            pairs.render(gain, sides.each_mut().map(|side| &mut side[..stretch]));
            for ((side, hertz), phase) in sides.iter().zip(HERTZ).zip([0.25, 0.0]) {
                for (index, &sample) in side[..stretch].iter().enumerate() {
                    let cycles = hertz * f64::from(time + index as u32) / f64::from(SAMPLE_RATE);
                    let exact = 0.5 * (TAU * (cycles + phase)).sin();
                    assert!(
                        (f64::from(sample) - exact).abs() < 1e-5,
                        "{hertz} at {time}"
                    );
                }
            }
            time += stretch as u32;
        }
    }
}
