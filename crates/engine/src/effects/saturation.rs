//! Gentle rounding of peaks, which adds a little warmth.

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{audio::StereoBlock, music::Music};

/// Settings of [`EffectSettings::Saturation`](super::EffectSettings::Saturation).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SaturationSettings {
    /// How early the rounding sets in, above 0. The output never exceeds the inverse of this.
    pub drive: f32,
}

/// The effect.
///
/// The curve is a cubic, which adds nothing above the third harmonic. Sound below a sixth of the
/// sample rate, 8 kHz at the usual one, therefore cannot fold back, and no oversampling is needed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Saturation {
    settings: SaturationSettings,
}

impl Saturation {
    pub(super) const fn new(settings: SaturationSettings) -> Self {
        Self { settings }
    }
}

impl Effect for Saturation {
    fn process(
        &mut self,
        _music: &Music,
        _sidechain: Option<&StereoBlock>,
        audio: &mut StereoBlock,
    ) {
        let drive = self.settings.drive;
        for sample in audio.left.iter_mut().chain(&mut audio.right) {
            *sample = round_off(*sample * drive) / drive;
        }
    }
}

/// A straight line near zero that bends until it is flat at 1.
fn round_off(x: f32) -> f32 {
    let x = x.clamp(-1.5, 1.5);
    x - x * x * x * (4.0 / 27.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        effects::EffectSettings,
        test_sound::{level_at, run, scaled, sine},
    };

    fn saturate(drive: f32, frequency: f64, amplitude: f32) -> Vec<f32> {
        let settings = EffectSettings::Saturation(SaturationSettings { drive });
        run(settings, scaled(sine(frequency, 0.5), amplitude)).left
    }

    #[test]
    fn adds_only_a_third_harmonic_that_grows_with_level() {
        let harmonics = |amplitude| {
            let heard = saturate(1.0, 1_000.0, amplitude);
            [1.0, 2.0, 3.0, 5.0].map(|n| level_at(&heard, 1_000.0 * n))
        };
        let quiet = harmonics(0.1);
        let loud = harmonics(1.0);
        assert!((quiet[0] + 20.0).abs() < 0.1 && quiet[2] - quiet[0] < -60.0);
        assert!((-32.0..-24.0).contains(&(loud[2] - loud[0])), "{loud:?}");
        assert!(loud[1].max(loud[3]) < -90.0, "{loud:?}");
    }

    #[test]
    fn high_sound_does_not_fold_back() {
        // The fifth harmonic, were there one, would land on 48 - 5 * 7.5 = 10.5 kHz.
        let heard = saturate(1.0, 7_500.0, 1.0);
        assert!(level_at(&heard, 10_500.0) < -90.0);
    }

    #[test]
    fn output_stays_below_the_inverse_of_the_drive() {
        for drive in [0.1, 1.0, 10.0] {
            let peak = saturate(drive, 100.0, 1_000.0);
            let peak = peak.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
            assert!((peak * drive - 1.0).abs() < 1e-6);
        }
    }
}
