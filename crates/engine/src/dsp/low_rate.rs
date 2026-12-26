//! Conversion to a sixth of the sample rate and back, for sound that is kept for long.

use serde::{Deserialize, Serialize};

use super::sum;
use crate::audio::{BLOCK, SAMPLE_RATE};

/// Samples for each frame at the low rate.
const RATIO: usize = 6;

/// Frames per second at the low rate.
pub(crate) const LOW_RATE: u32 = SAMPLE_RATE / RATIO as u32;

/// Length of the low-pass in samples.
const TAPS: usize = 72;

/// Its second half, which mirrors the first.
///
/// An optimal (Parks-McClellan) design: flat up to 2.4 kHz, 13 dB down at 4 kHz, where sound starts
/// to fold back, and 73 dB down from 5 kHz.
const SIDE: [f32; TAPS / 2] = [
    0.148_607_7,
    0.137_194_9,
    0.116_053_4,
    0.088_237_5,
    0.057_612_3,
    0.028_165_1,
    0.003_329,
    -0.014_545,
    -0.024_476_1,
    -0.026_859_5,
    -0.023_215_9,
    -0.015_759_3,
    -0.006_889_7,
    0.001_275_5,
    0.007_243_4,
    0.010_305_9,
    0.010_514_6,
    0.008_504_3,
    0.005_230_9,
    0.001_694,
    -0.001_290_3,
    -0.003_226_4,
    -0.003_973_3,
    -0.003_689_3,
    -0.002_721_3,
    -0.001_475_3,
    -0.000_306_8,
    0.000_550_6,
    0.001_005_8,
    0.001_091_5,
    0.000_918_5,
    0.000_623_6,
    0.000_325_8,
    0.000_101_5,
    -0.000_020_8,
    -0.000_136_8,
];

const LOW_PASS: [f32; TAPS] = {
    let mut taps = [0.0; TAPS];
    let mut index = 0;
    while index < TAPS / 2 {
        taps[TAPS / 2 + index] = SIDE[index];
        taps[TAPS / 2 - 1 - index] = SIDE[index];
        index += 1;
    }
    taps
};

/// Frames that make up one sample on the way back.
const FRAMES: usize = TAPS / RATIO;

/// The part of the low-pass that meets the last frames, oldest first, for every sample from one
/// frame to the next.
const PARTS: [[f32; FRAMES]; RATIO] = {
    let mut parts = [[0.0; FRAMES]; RATIO];
    let mut index = 0;
    while index < TAPS {
        parts[index % RATIO][FRAMES - 1 - index / RATIO] = LOW_PASS[index] * RATIO as f32;
        index += 1;
    }
    parts
};

/// The filters of both directions, for one channel.
///
/// Sound up to 2.4 kHz stays as it is.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct LowRate {
    /// The last samples that came in, oldest first. In parts, because longer arrays cannot be
    /// serialized.
    samples: [[f32; FRAMES]; RATIO],
    /// The last frames that go out, oldest first.
    frames: [f32; FRAMES],
    /// Samples since the last frame. A block does not hold a whole number of frames.
    phase: usize,
}

impl LowRate {
    /// Samples by which sound is late after going down and up.
    pub(crate) const LATENCY: usize = TAPS - 1;

    /// Hands every frame to `convert`, and replaces the sound by what that returns.
    pub(crate) fn process(
        &mut self,
        audio: &mut [f32; BLOCK],
        mut convert: impl FnMut(f32) -> f32,
    ) {
        let mut samples = [0.0; TAPS + BLOCK];
        samples[..TAPS].copy_from_slice(self.samples.as_flattened());
        samples[TAPS..].copy_from_slice(audio);
        let newest = &samples[BLOCK..];
        self.samples.as_flattened_mut().copy_from_slice(newest);

        for (index, sample) in audio.iter_mut().enumerate() {
            if self.phase == 0 {
                let last = &samples[index + 1..][..TAPS];
                self.frames.rotate_left(1);
                self.frames[FRAMES - 1] = convert(dot(last, &LOW_PASS));
            }
            *sample = dot(&self.frames, &PARTS[self.phase]);
            self.phase = (self.phase + 1) % RATIO;
        }
    }
}

/// Adds up the products of two lists whose length is a multiple of four.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0.0; 4];
    for (a, b) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        for (lane, (a, b)) in lanes.iter_mut().zip(a.iter().zip(b)) {
            *lane += a * b;
        }
    }
    sum(lanes)
}

#[cfg(test)]
mod tests {
    use std::array;

    use super::*;
    use crate::test_sound::{level_at, sine};

    /// A sine after going down and up again.
    fn round_trip(frequency: f64) -> Vec<f32> {
        let mut rate = LowRate::default();
        let blocks = sine(frequency, 0.5).flat_map(|block| {
            let mut sound = array::from_fn(|i| block.left[i]);
            rate.process(&mut sound, |frame| frame);
            sound
        });
        blocks.skip(4_800).collect()
    }

    #[test]
    fn low_sound_survives() {
        for frequency in [100.0, 1_000.0, 2_350.0] {
            let level = level_at(&round_trip(frequency), frequency);
            assert!(level.abs() < 0.1, "{frequency}: {level} dB");
        }
    }

    #[test]
    fn nothing_folds_into_the_range_of_the_notes() {
        let folded = |frequency: f64, to: f64| level_at(&round_trip(frequency), to);
        for frequency in [5_100.0, 6_000.0, 7_500.0, 8_500.0, 12_000.0, 17_000.0] {
            let rate = f64::from(LOW_RATE);
            let to = (frequency - rate * (frequency / rate).round()).abs();
            let level = folded(frequency, to);
            assert!(level < -70.0, "{frequency} to {to}: {level} dB");
        }
        // The way back leaves no mirror image of a note either.
        for image in [7_000.0, 9_000.0, 15_000.0] {
            let level = folded(1_000.0, image);
            assert!(level < -70.0, "{image}: {level} dB");
        }
    }
}
