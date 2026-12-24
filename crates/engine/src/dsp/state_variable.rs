//! A filter that separates low from high.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::audio::SAMPLE_RATE;

/// The highest Q without a peak at the cutoff.
pub(crate) const FLAT: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Below this, a fading state becomes zero, as with [`audio::flush`](crate::audio::flush).
const SILENT: f64 = 1e-15;

/// Separates low from high in two channels, with a slope of 12 dB per octave and no color of its
/// own.
///
/// The structure is Andrew Simper's trapezoidal state variable filter. It stays accurate at low
/// cutoffs and stable at any setting, and its double precision keeps deep cuts free of noise. It
/// costs about 0.3 ms per second of sound in WebAssembly. Several in a row in the same loop cost
/// little more than one, because each mostly waits for its own last result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StateVariable {
    damping: f64,
    gains: [f64; 3],
    first: [f64; 2],
    second: [f64; 2],
}

/// What lies on either side of the cutoff, for each channel.
pub(crate) struct Split {
    pub(crate) low: [f32; 2],
    pub(crate) high: [f32; 2],
}

/// The cutoff, given in hertz, as the equations of the filter need it. It makes up for the way in
/// which a digital filter squeezes all frequencies into half the sample rate.
pub(crate) fn warped(cutoff: f32) -> f64 {
    (PI * f64::from(cutoff) / f64::from(SAMPLE_RATE)).tan()
}

impl StateVariable {
    /// A silent filter. `cutoff` is in hertz, from 10 to 20000. `q` is the height of the peak there,
    /// from 0.5 to 20.
    pub(crate) fn new(cutoff: f32, q: f32) -> Self {
        Self::from_prototype(warped(cutoff), 1.0 / f64::from(q))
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

    /// Filters the next sample of each channel.
    pub(crate) fn split(&mut self, input: [f32; 2]) -> Split {
        let mut split = Split {
            low: [0.0; 2],
            high: [0.0; 2],
        };
        for c in 0..2 {
            let input = f64::from(input[c]);
            let [band, low] = self.step(c, input);
            split.low[c] = low as f32;
            split.high[c] = (input - self.damping * band - low) as f32;
        }
        split
    }

    /// Moves one channel on by a sample, and returns what lies around the cutoff and what lies
    /// below it. With the input, they add up to any curve of second order.
    pub(crate) fn step(&mut self, channel: usize, input: f64) -> [f64; 2] {
        let (first, second) = (self.first[channel], self.second[channel]);
        let rest = input - second;
        let band = self.gains[0] * first + self.gains[1] * rest;
        let low = second + self.gains[1] * first + self.gains[2] * rest;
        self.first[channel] = 2.0 * band - first;
        self.second[channel] = 2.0 * low - second;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sound::{level_at, sine};

    /// Levels below and above a cutoff of 1 kHz, of a sine at this frequency.
    fn levels(frequency: f64, q: f32) -> [f64; 2] {
        let mut filter = StateVariable::new(1_000.0, q);
        let [mut low, mut high] = [Vec::new(), Vec::new()];
        for sample in sine(frequency, 1.0).flat_map(|block| block.left) {
            let split = filter.split([sample, 0.0]);
            low.push(split.low[0]);
            high.push(split.high[0]);
            assert!(split.low[1].abs() + split.high[1].abs() <= 0.0);
        }
        [low, high].map(|sound| level_at(&sound[24_000..], frequency))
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
