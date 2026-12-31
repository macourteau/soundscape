//! A filter that separates low from high.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use super::Pair;
use crate::audio::{Rate, SAMPLE_RATE};

/// The highest Q without a peak at the cutoff.
pub(crate) const FLAT: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// The highest cutoff in hertz.
const HIGHEST: f32 = 20_000.0;

/// Below this, a fading state becomes zero, as with [`audio::flush`](crate::audio::flush).
const SILENT: f64 = 1e-15;

/// Separates low from high in two channels, with a slope of 12 dB per octave and no color of its
/// own.
///
/// The structure is Andrew Simper's trapezoidal state variable filter. It stays accurate at low
/// cutoffs and stable at any setting, and its double precision keeps deep cuts free of noise. It
/// costs about 0.2 ms per second of sound in WebAssembly. Several in a row in the same loop cost
/// little more than one, because each mostly waits for its own last result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StateVariable {
    damping: f64,
    gains: [f64; 3],
    first: [f64; 2],
    second: [f64; 2],
}

/// The cutoff, given in hertz, as the equations of the filter need it. It makes up for the way in
/// which a digital filter squeezes all frequencies into half the sample rate. A cutoff above 20000
/// stays there.
///
/// It does so as at the rate of the clock whatever the rate is, so that a filter sounds the same and
/// is stable at all of them.
pub(crate) fn warped(cutoff: f32, rate: Rate) -> f64 {
    (PI * f64::from(cutoff.min(HIGHEST)) / f64::from(SAMPLE_RATE)).tan() / rate.per_tick()
}

/// The same for the left and the right channel.
#[inline]
pub(crate) fn both(value: impl Fn(usize) -> f64) -> [f64; 2] {
    [value(0), value(1)]
}

impl StateVariable {
    /// A silent filter. `cutoff` is in hertz, from 10 to 20000. A higher one stays there.
    /// `q` is the height of the peak at the cutoff, from 0.5 to 20.
    pub(crate) fn new(cutoff: f32, q: f32, rate: Rate) -> Self {
        Self::from_prototype(warped(cutoff, rate), 1.0 / f64::from(q))
    }

    /// A silent filter from a cutoff that is already [`warped`], and the damping, which is 1 / Q.
    pub(crate) fn from_prototype(warped: f64, damping: f64) -> Self {
        let first = 1.0 / (1.0 + warped * (warped + damping));
        Self {
            damping,
            gains: [first, warped * first, warped * warped * first],
            first: [0.0; 2],
            second: [0.0; 2],
        }
    }

    /// Keeps the low part of the next samples on both sides, which have the same length. Meanwhile
    /// the filter moves to another cutoff and `q`.
    ///
    /// The gains go there in a straight line, which costs one tangent for each call and little for
    /// each sample. The filter is stable on the way: no setting adds to the energy of the state,
    /// so a mixture of two does not either. It needs no [`flush`](Self::flush).
    pub(crate) fn low_pass(&mut self, cutoff: f32, q: f32, rate: Rate, sides: [&mut [f32]; 2]) {
        let [left, right] = sides;
        let warped = warped(cutoff, rate);
        let Self { damping, gains, .. } = Self::from_prototype(warped, 1.0 / f64::from(q));
        let samples = left.len() as f64;
        let steps = [0, 1, 2].map(|i| (gains[i] - self.gains[i]) / samples);
        // The filter falls to nothing at half the sample rate. A share of the highs, or taking one
        // away, gives it the slope that it has at the rate of the clock.
        let share = (rate.per_tick().powi(2) - 1.0) * warped * warped * 2.0 / 3.0;
        for (left, right) in left.iter_mut().zip(right) {
            for (gain, step) in self.gains.iter_mut().zip(steps) {
                *gain += step;
            }
            let input = [*left, *right].map(f64::from);
            let [band, low] = self.step(input);
            let high = both(|c| input[c] - self.damping * band[c] - low[c]);
            [*left, *right] = both(|c| low[c] + high[c] * share).map(|sample| sample as f32);
        }
        (self.damping, self.gains) = (damping, gains);
        self.flush();
    }

    /// Moves both channels on by a sample, and returns what lies above the cutoff.
    pub(crate) fn high(&mut self, input: [f32; 2]) -> [f32; 2] {
        let input = input.map(f64::from);
        let [band, low] = self.step(input);
        both(|c| input[c] - self.damping * band[c] - low[c]).map(|high| high as f32)
    }

    /// The same for what lies below it.
    #[cfg(test)]
    pub(crate) fn low(&mut self, input: [f32; 2]) -> [f32; 2] {
        self.step(input.map(f64::from))[1].map(|low| low as f32)
    }

    /// What is left of earlier sound, for [`TwoSamples::step`].
    pub(crate) fn state(&self) -> [Pair; 2] {
        [self.first, self.second].map(Pair::from)
    }

    /// Puts back what [`state`](Self::state) has become.
    pub(crate) fn set_state(&mut self, state: [Pair; 2]) {
        [self.first, self.second] = state.map(Pair::lanes);
    }

    /// Moves both channels on by a sample, and returns what lies around the cutoff and what lies
    /// below it. With the input, they add up to any curve of second order.
    ///
    /// Every line is for both channels, so that they share the vector instructions.
    #[inline]
    pub(crate) fn step(&mut self, input: [f64; 2]) -> [[f64; 2]; 2] {
        let Self {
            gains,
            first,
            second,
            ..
        } = self;
        let rest = both(|c| input[c] - second[c]);
        let band = both(|c| gains[0] * first[c] + gains[1] * rest[c]);
        let low = both(|c| second[c] + gains[1] * first[c] + gains[2] * rest[c]);
        *first = both(|c| 2.0 * band[c] - first[c]);
        *second = both(|c| 2.0 * low[c] - second[c]);
        [band, low]
    }

    /// Ends a fade far below hearing. Call it once per block: testing every sample would nearly
    /// double the cost, and in one block no state can fall from here to a denormal number.
    pub(crate) fn flush(&mut self) {
        for (first, second) in self.first.iter_mut().zip(&mut self.second) {
            // One part alone may be tiny while it still moves the other.
            if first.abs().max(second.abs()) < SILENT {
                (*first, *second) = (0.0, 0.0);
            }
        }
    }
}

/// Moves a [`StateVariable`] on by two samples at once, and mixes the input with what lies around the
/// cutoff and below it.
///
/// One sample at a time, the filter mostly waits for its own last result. Here the state after two
/// samples, and the output at both, are sums of the state before them and the two inputs. The result
/// is the same but for rounding, in half the time or less.
///
/// Every row holds the shares of the first and the second part of the state, and of the first and the
/// second input. Two rows make the next state and two the output.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TwoSamples([[f64; 4]; 4]);

impl TwoSamples {
    /// For a filter and the shares of the input, of what lies around the cutoff and of what lies
    /// below it.
    pub(crate) fn new(filter: &StateVariable, mix: &[f64; 3]) -> Self {
        let [g0, g1, g2] = filter.gains;
        // The next state and the output of one sample, as shares of the state and the input.
        let next = [
            [2.0 * g0 - 1.0, -2.0 * g1, 2.0 * g1],
            [2.0 * g1, 1.0 - 2.0 * g2, 2.0 * g2],
        ];
        let output = [
            mix[1] * g0 + mix[2] * g1,
            mix[2] * (1.0 - g2) - mix[1] * g1,
            mix[0] + mix[1] * g1 + mix[2] * g2,
        ];
        // The same for the sample after it.
        let later = |row: [f64; 3]| {
            let of = |i: usize| row[0] * next[0][i] + row[1] * next[1][i];
            [of(0), of(1), of(2), row[2]]
        };
        let [first, second, input] = output;
        Self([
            later(next[0]),
            later(next[1]),
            [first, second, input, 0.0],
            later(output),
        ])
    }

    /// The next two samples of both channels.
    #[inline]
    pub(crate) fn step(&self, state: &mut [Pair; 2], input: [Pair; 2]) -> [Pair; 2] {
        let [first, second] = *state;
        let sum = |row: usize| {
            let [a, b, c, d] = self.0[row].map(Pair::splat);
            (a * first + b * second) + (c * input[0] + d * input[1])
        };
        *state = [sum(0), sum(1)];
        let [a, b, c, _] = self.0[2].map(Pair::splat);
        [(a * first + b * second) + c * input[0], sum(3)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::BLOCK,
        test_sound::{level_at, noise, peak, sine},
    };

    /// Levels below and above a cutoff of 1 kHz, of a sine at this frequency.
    fn levels(frequency: f64, q: f32) -> [f64; 2] {
        [StateVariable::low, StateVariable::high]
            .map(|side| {
                let mut filter = StateVariable::new(1_000.0, q, Rate::CLOCK);
                let sound = sine(frequency, 1.0).flat_map(|block| block.left);
                let filtered = sound.map(|sample| {
                    let [heard, other] = side(&mut filter, [sample, 0.0]);
                    assert!(other.abs() <= 0.0);
                    heard
                });
                filtered.collect::<Vec<_>>()
            })
            .map(|sound| level_at(&sound[24_000..], frequency))
    }

    #[test]
    fn falls_12_db_per_octave_beyond_the_cutoff() {
        let [low, high] = levels(100.0, FLAT);
        assert!(low.abs() < 0.1 && (high + 40.0).abs() < 0.2);
        let [low, high] = levels(4_000.0, FLAT);
        assert!((low + 24.0).abs() < 1.0 && high.abs() < 0.1);
        for level in levels(1_000.0, FLAT) {
            assert!((level + 3.0).abs() < 0.1);
        }
    }

    #[test]
    fn q_is_the_gain_at_the_cutoff() {
        for level in levels(1_000.0, 4.0) {
            assert!((level - 20.0 * 4.0_f64.log10()).abs() < 0.1, "{level}");
        }
    }

    /// Noise through a filter that gets another cutoff with every stretch of samples.
    fn moving(cutoff: impl Fn(usize) -> f32, stretch: usize, q: f32) -> Vec<f32> {
        let mut filter = StateVariable::new(cutoff(0), q, Rate::CLOCK);
        let sound = noise(1.0, 0.5).flat_map(|block| block.left);
        let mut left: Vec<_> = sound.collect();
        let mut right = left.clone();
        let sides = left.chunks_mut(stretch).zip(right.chunks_mut(stretch));
        for (index, (left, right)) in sides.enumerate() {
            filter.low_pass(cutoff((index + 1) * stretch), q, Rate::CLOCK, [left, right]);
        }
        assert_eq!(left, right);
        left
    }

    #[test]
    fn cutoff_moves_smoothly_within_a_block() {
        // Three octaves up and down again in a quarter of a second, as in a sharp pluck.
        let cutoff = |time: usize| {
            let way = (time as f32 / 12_000.0 * std::f32::consts::PI).sin().abs();
            300.0 * (3.0 * way).exp2()
        };
        let [blocks, exact] = [BLOCK, 1].map(|stretch| moving(cutoff, stretch, 2.0));
        let error: Vec<_> = blocks.iter().zip(&exact).map(|(a, b)| a - b).collect();
        // It would be 0.07 if each block kept one cutoff.
        assert!(peak(&error) < 0.01, "{}", peak(&error));
    }

    #[test]
    fn stays_stable_when_the_cutoff_jumps() {
        // The second one is out of range.
        let cutoff = |time: usize| [10.0, 40_000.0, 500.0][time / BLOCK % 3];
        let loudest = peak(&moving(cutoff, BLOCK, 1.0));
        assert!(loudest < 2.0, "{loudest}");
    }

    /// Noise that differs between the sides, for the filter alone.
    fn stereo(seconds: f64) -> Vec<[f64; 2]> {
        let sound = noise(1.0, seconds).flat_map(|block| block.left);
        let sound: Vec<_> = sound.map(f64::from).collect();
        sound
            .iter()
            .zip(sound.iter().rev())
            .map(|(&a, &b)| [a, b])
            .collect()
    }

    #[test]
    fn two_samples_at_once_are_the_same_as_one_after_the_other() {
        let mix = [0.7, -1.3, 0.4];
        for (cutoff, q) in [(20.0, FLAT), (700.0, 0.6), (9_000.0, 8.0), (20_000.0, 0.5)] {
            let mut filter = StateVariable::new(cutoff, q, Rate::CLOCK);
            let two = TwoSamples::new(&filter, &mix);
            let mut state = filter.state();
            for input in stereo(0.2).as_chunks::<2>().0 {
                let heard = two.step(&mut state, input.map(Pair::from));
                for (input, heard) in input.iter().zip(heard) {
                    let [band, low] = filter.step(*input);
                    let expected = both(|c| mix[0] * input[c] + mix[1] * band[c] + mix[2] * low[c]);
                    let apart = both(|c| (heard.lanes()[c] - expected[c]).abs());
                    assert!(apart[0].max(apart[1]) < 1e-12, "{cutoff} Hz: {apart:?}");
                }
            }
        }
    }
}
