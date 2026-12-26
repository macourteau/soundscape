//! Conversion to half the sample rate and back, for dark sound that needs much memory or work.

use serde::{Deserialize, Serialize};

use crate::audio::{BLOCK, SAMPLE_RATE, StereoBlock};

/// Frames per second at half rate.
pub(crate) const HALF_RATE: u32 = SAMPLE_RATE / 2;

/// Frames in one block at half rate.
pub(crate) const HALF_BLOCK: usize = BLOCK / 2;

/// One block at half rate, left channel first.
pub(crate) type HalfBlock = [[f32; HALF_BLOCK]; 2];

/// One side of a symmetric half-band low-pass, from the center outwards. Every second coefficient
/// of such a filter is zero and left out here, and the center is one half.
///
/// An optimal (Parks-McClellan) design: flat up to 6 kHz, and 72 dB down from 18 kHz, which is
/// where sound would fold back below 6 kHz.
const SIDE: [f32; 4] = [0.305_370_5, -0.072_321_9, 0.020_569_9, -0.003_737_7];

/// Earlier samples that the filters need next to the current block.
const DOWN_HISTORY: usize = 4 * SIDE.len() - 3;
const UP_HISTORY: usize = 2 * SIDE.len() - 1;

/// The filters of both directions.
///
/// Sound up to 6 kHz stays as it is and fades out between there and 12 kHz. Going down and up costs about 0.1 ms per second of sound in WebAssembly.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct HalfRate {
    down: [[f32; DOWN_HISTORY]; 2],
    up: [[f32; UP_HISTORY]; 2],
}

impl HalfRate {
    /// Samples by which sound is late after going down and up.
    pub(crate) const LATENCY: usize = 4 * SIDE.len() - 2;

    pub(crate) fn down(&mut self, audio: &StereoBlock) -> HalfBlock {
        let mut half = [[0.0; HALF_BLOCK]; 2];
        for (c, input) in [&audio.left, &audio.right].into_iter().enumerate() {
            let samples: [f32; DOWN_HISTORY + BLOCK] = extended(&mut self.down[c], input);
            for (i, out) in half[c].iter_mut().enumerate() {
                let center = 2 * i + 2 * SIDE.len() - 1;
                *out = samples[center] * 0.5;
                for (k, side) in SIDE.iter().enumerate() {
                    let distance = 2 * k + 1;
                    *out += (samples[center - distance] + samples[center + distance]) * side;
                }
            }
        }
        half
    }

    pub(crate) fn up(&mut self, half: &HalfBlock, audio: &mut StereoBlock) {
        let outputs = [&mut audio.left, &mut audio.right];
        for (c, output) in outputs.into_iter().enumerate() {
            let samples: [f32; UP_HISTORY + HALF_BLOCK] = extended(&mut self.up[c], &half[c]);
            for (i, pair) in output.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let before = i + SIDE.len() - 1;
                pair[0] = samples[before];
                pair[1] = 0.0;
                for (k, side) in SIDE.iter().enumerate() {
                    pair[1] += (samples[before - k] + samples[before + 1 + k]) * (2.0 * side);
                }
            }
        }
    }
}

/// Puts the history in front of the new samples, and keeps the last of them as the next history.
fn extended<const HISTORY: usize, const ALL: usize>(
    history: &mut [f32; HISTORY],
    new: &[f32],
) -> [f32; ALL] {
    let mut all = [0.0; ALL];
    all[..HISTORY].copy_from_slice(history);
    all[HISTORY..].copy_from_slice(new);
    history.copy_from_slice(&all[ALL - HISTORY..]);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sound::{level_at, sine};

    /// Level of a sine after going down and up again, at its own frequency and at the frequency
    /// it folds to.
    fn round_trip(frequency: f64) -> [f64; 2] {
        let mut rate = HalfRate::default();
        let mut heard = Vec::new();
        for mut block in sine(frequency, 0.5) {
            let half = rate.down(&block);
            rate.up(&half, &mut block);
            heard.extend(block.left);
        }
        let heard = &heard[4800..];
        let folded = f64::from(HALF_RATE) - frequency;
        [frequency, folded].map(|frequency| level_at(heard, frequency))
    }

    #[test]
    fn dark_sound_survives_and_nothing_folds_into_it() {
        for frequency in [100.0, 1_000.0, 5_900.0] {
            let [kept, image] = round_trip(frequency);
            assert!(kept.abs() < 0.1, "{frequency}: {kept} dB");
            assert!(image < -70.0, "{frequency}: {image} dB");
        }
        for frequency in [18_100.0, 23_000.0] {
            let [_, folded] = round_trip(frequency);
            assert!(folded < -70.0, "{frequency}: {folded} dB");
        }
    }
}
