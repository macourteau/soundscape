use std::{array, f64::consts::TAU};

use serde::{Deserialize, Serialize};

use super::sum;
use crate::audio::{Rate, flush};

/// As many as a vector instruction computes at a time.
const LANES: usize = 4;

/// Four sines that fade by themselves, each with its own frequency and decay. For anything that is
/// struck or plucked.
///
/// Each is a point that turns around the origin and closes in on it, which takes no trigonometry.
/// The frequency cannot be changed without starting the tone again. Single precision is enough: it
/// shifts a tone by less than a thousandth of a hertz. Four cost about 0.08 ms per second of sound
/// in WebAssembly.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct DecayingSines {
    x: [f32; LANES],
    y: [f32; LANES],
    /// One sample's turn and decay.
    turn_x: [f32; LANES],
    turn_y: [f32; LANES],
}

impl DecayingSines {
    /// How many sines there are.
    pub(crate) const COUNT: usize = LANES;

    /// Starts one tone at the beginning of its cycle. `damping` is how fast it fades, in nepers
    /// (8.7 dB) per second.
    pub(crate) fn start(&mut self, lane: usize, hertz: f64, level: f32, damping: f32, rate: Rate) {
        self.start_at(0.0, lane, hertz, level, damping, rate);
    }

    /// The same at a place in its cycle, from 0 to 1.
    pub(crate) fn start_at(
        &mut self,
        phase: f64,
        lane: usize,
        hertz: f64,
        level: f32,
        damping: f32,
        rate: Rate,
    ) {
        let rate = f64::from(rate.hertz());
        let angle = hertz / rate * TAU;
        let decay = (-f64::from(damping) / rate).exp();
        let (sin, cos) = (TAU * phase).sin_cos();
        self.x[lane] = level * cos as f32;
        self.y[lane] = level * sin as f32;
        self.turn_x[lane] = (angle.cos() * decay) as f32;
        self.turn_y[lane] = (angle.sin() * decay) as f32;
    }

    /// Makes all tones fade faster from now on: every sample leaves only this share of the level that
    /// it would have.
    pub(crate) fn damp(&mut self, decay: f32) {
        self.turn_x = self.turn_x.map(|turn| turn * decay);
        self.turn_y = self.turn_y.map(|turn| turn * decay);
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

    /// The present sample of all tones together. Each starts at zero.
    #[inline]
    pub(crate) fn sample(&self) -> f32 {
        sum(self.y)
    }

    /// The same with every tone a quarter of a cycle ahead.
    #[inline]
    pub(crate) fn sample_ahead(&self) -> f32 {
        sum(self.x)
    }

    /// The first tone alone, a quarter of a cycle ahead.
    #[inline]
    pub(crate) fn first_ahead(&self) -> f32 {
        self.x[0]
    }

    /// The sum of the squared levels of the tones.
    pub(crate) fn energy(&self) -> f32 {
        sum(array::from_fn(|lane| {
            self.x[lane] * self.x[lane] + self.y[lane] * self.y[lane]
        }))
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
    use crate::audio::SAMPLE_RATE;

    #[test]
    fn tone_keeps_its_frequency_and_fades_at_its_rate() {
        let mut tones = DecayingSines::default();
        tones.start(0, 440.0, 0.5, 0.0, Rate::CLOCK);
        tones.start(2, 100.0, 1.0, 2.0, Rate::CLOCK);
        for sample in 1..=10 * SAMPLE_RATE {
            tones.advance();
            if sample % (SAMPLE_RATE / 4) == 0 {
                let seconds = f64::from(sample) / f64::from(SAMPLE_RATE);
                let steady = (seconds * 440.0 * TAU).sin_cos();
                assert!((f64::from(tones.y[0]) - 0.5 * steady.0).abs() < 0.005);
                assert!((f64::from(tones.x[0]) - 0.5 * steady.1).abs() < 0.005);
                let level = tones.y[2].hypot(tones.x[2]);
                let expected = (-2.0 * seconds).exp();
                assert!((f64::from(level) / expected - 1.0).abs() < 0.05, "{level}");
            }
        }
        assert!((tones.energy() - 0.25).abs() < 0.005);
        assert!((tones.sample() - tones.y[0]).abs() < 1e-6);
        assert!((tones.sample_ahead() - tones.x[0]).abs() < 1e-6);
        assert_eq!([tones.y[1], tones.y[3]], [0.0; 2]);
    }

    #[test]
    fn faded_tones_end_in_silence_and_not_in_denormal_numbers() {
        let mut tones = DecayingSines::default();
        tones.start(1, 3000.0, 1.0, 50.0, Rate::CLOCK);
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
