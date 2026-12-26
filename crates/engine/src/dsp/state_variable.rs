//! A filter that separates low from high.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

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

    /// The three numbers that decide what the filter does. A mixture of those of two filters is a
    /// stable filter too, so they may go from one to the other in a straight line.
    pub(crate) const fn gains_mut(&mut self) -> &mut [f64; 3] {
        &mut self.gains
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

    /// Whether silence stays silence, because nothing is left of any earlier sound.
    pub(crate) fn is_silent(&self) -> bool {
        let mut state = self.first.iter().chain(&self.second);
        state.all(|&part| part == 0.0)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sound::{level_at, sine};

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
}
