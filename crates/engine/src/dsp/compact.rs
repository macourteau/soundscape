//! Samples in half the memory, for long delays.

use serde::{Deserialize, Serialize};

/// The loudest sample that fits, 12 dB above full scale. Louder ones are cut off there.
const LOUDEST: f32 = 4.0;

/// A sample in two bytes, which are also all that a snapshot needs for it.
///
/// It holds the square root of the sample, so that the steps get finer as the sound gets quieter:
/// the error is at most -78 dB at full scale, and -118 dB for a sound at -80 dB. The steps go down
/// to -168 dB. Values are always rounded towards zero, so what passes through again and again, each
/// time a little quieter, ends in true silence.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Compact([u8; 2]);

impl From<f32> for Compact {
    fn from(sample: f32) -> Self {
        let root = (sample.abs() / LOUDEST).sqrt() * f32::from(i16::MAX);
        // The conversion rounds towards zero and stops at the largest number.
        let steps = root.copysign(sample) as i16;
        Self(steps.to_le_bytes())
    }
}

impl From<Compact> for f32 {
    fn from(compact: Compact) -> Self {
        let root = Self::from(i16::from_le_bytes(compact.0)) / Self::from(i16::MAX);
        root * root.abs() * LOUDEST
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passed(sample: f32) -> f32 {
        Compact::from(sample).into()
    }

    #[test]
    fn error_shrinks_with_the_sound() {
        for (level, limit) in [(0.0, -77.0), (-40.0, -97.0), (-80.0, -117.0)] {
            let peak = 10.0_f32.powf(level / 20.0);
            let samples = (-1000..=1000).map(|step| peak * step as f32 / 1000.0);
            let worst = samples.map(|s| (passed(s) - s).abs()).fold(0.0, f32::max);
            assert!(20.0 * worst.log10() < limit, "{level} dB: {worst}");
        }
    }

    #[test]
    fn never_grows_and_stops_at_the_loudest() {
        for sample in [0.0, 1e-9, -3e-6, 0.02, -0.7, 3.9] {
            let heard = passed(sample);
            assert!(heard.abs() <= sample.abs() * (1.0 + 1e-6) && heard * sample >= 0.0);
        }
        assert!((passed(9.0) - LOUDEST).abs() < 1e-6);
        assert!((passed(-9.0) + LOUDEST).abs() < 1e-3);
    }

    #[test]
    fn a_fading_sound_reaches_zero() {
        let mut sample = 1.0;
        for _ in 0..200 {
            sample = passed(sample * 0.9);
        }
        assert_eq!(Compact::from(sample), Compact::default());
    }
}
