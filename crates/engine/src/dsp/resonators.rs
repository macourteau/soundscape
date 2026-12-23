//! Sines that fade by themselves, for anything that is struck or plucked.

use std::{array, f64::consts::TAU};

use serde::{Deserialize, Serialize};

use crate::audio::{SAMPLE_RATE, flush};

/// Tones in one [`Resonators`]: as many as a vector instruction computes at a time.
pub(crate) const LANES: usize = 4;

/// Four pure tones, each with its own frequency and exponential decay.
///
/// Each tone is a point that turns around the origin and closes in on it, so it costs four
/// multiplications per sample and no trigonometry. The frequency cannot be changed without
/// starting the tone again. Single precision is enough: it shifts a tone by less than a thousandth
/// of a hertz.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Resonators {
    x: [f32; LANES],
    y: [f32; LANES],
    /// One sample's turn and decay.
    turn_x: [f32; LANES],
    turn_y: [f32; LANES],
}

impl Resonators {
    /// Starts one tone at the beginning of its cycle. `damping` is how fast it fades, in nepers
    /// (8.7 dB) per second.
    pub(crate) fn start(&mut self, lane: usize, hertz: f64, level: f32, damping: f32) {
        let angle = hertz / f64::from(SAMPLE_RATE) * TAU;
        let decay = (-f64::from(damping) / f64::from(SAMPLE_RATE)).exp();
        self.x[lane] = level;
        self.y[lane] = 0.0;
        self.turn_x[lane] = (angle.cos() * decay) as f32;
        self.turn_y[lane] = (angle.sin() * decay) as f32;
    }

    /// Moves on by one sample.
    #[inline]
    pub(crate) fn advance(&mut self) {
        for lane in 0..LANES {
            let (x, y) = (self.x[lane], self.y[lane]);
            self.x[lane] = x * self.turn_x[lane] - y * self.turn_y[lane];
            self.y[lane] = x * self.turn_y[lane] + y * self.turn_x[lane];
        }
    }

    /// The tones as sines, which start at zero.
    #[inline]
    pub(crate) const fn sines(&self) -> [f32; LANES] {
        self.y
    }

    /// The same tones a quarter of a cycle ahead.
    #[inline]
    pub(crate) const fn cosines(&self) -> [f32; LANES] {
        self.x
    }

    /// The sum of the squared levels of the tones.
    pub(crate) fn energy(&self) -> f32 {
        let squares: [f32; LANES] =
            array::from_fn(|lane| self.x[lane] * self.x[lane] + self.y[lane] * self.y[lane]);
        squares.iter().sum()
    }

    /// Ends tones that have faded far below hearing. To be called at least once per block, because
    /// a tone that fades much faster than its neighbours would otherwise end in denormal numbers.
    pub(crate) fn settle(&mut self) {
        self.x = self.x.map(flush);
        self.y = self.y.map(flush);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tone_keeps_its_frequency_and_fades_at_its_rate() {
        let mut tones = Resonators::default();
        tones.start(0, 440.0, 0.5, 0.0);
        tones.start(2, 100.0, 1.0, 2.0);
        for sample in 1..=10 * SAMPLE_RATE {
            tones.advance();
            if sample % (SAMPLE_RATE / 4) == 0 {
                let seconds = f64::from(sample) / f64::from(SAMPLE_RATE);
                let steady = (seconds * 440.0 * TAU).sin_cos();
                assert!((f64::from(tones.sines()[0]) - 0.5 * steady.0).abs() < 0.005);
                assert!((f64::from(tones.cosines()[0]) - 0.5 * steady.1).abs() < 0.005);
                let level = tones.sines()[2].hypot(tones.cosines()[2]);
                let expected = (-2.0 * seconds).exp();
                assert!((f64::from(level) / expected - 1.0).abs() < 0.05, "{level}");
            }
        }
        assert!((tones.energy() - 0.25).abs() < 0.005);
        assert_eq!([tones.sines()[1], tones.sines()[3]], [0.0; 2]);
    }

    #[test]
    fn faded_tones_end_in_silence_and_not_in_denormal_numbers() {
        let mut tones = Resonators::default();
        tones.start(1, 3000.0, 1.0, 50.0);
        for _ in 0..3 * SAMPLE_RATE / 128 {
            for _ in 0..128 {
                tones.advance();
            }
            tones.settle();
            let values = tones.x.iter().chain(&tones.y);
            assert!(values.into_iter().all(|value| !value.is_subnormal()));
        }
        assert!(tones.energy() <= 0.0);
    }
}
