//! Shapes the balance between low, middle and high.

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{
    audio::{Rate, StereoBlock},
    dsp::{StateVariable, warped},
    music::Music,
};

/// Settings of [`EffectSettings::Equalizer`](super::EffectSettings::Equalizer).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqualizerSettings {
    /// The bands, each of which hears the one before it. The same low-pass or high-pass twice falls
    /// by 24 instead of 12 dB per octave. Up to four cost little more than one.
    pub bands: &'static [BandSettings],
    /// Decibels for the whole sound, to make up for the loudness that the bands add or take.
    pub trim: f32,
}

/// One band of an equalizer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandSettings {
    /// What the band does.
    pub shape: BandShape,
    /// Where it does it, in hertz, from 10 to 20000: the center of a bell, the point where a shelf
    /// has half of its decibels, or the cutoff of a pass.
    pub frequency: f32,
    /// From 0.5 to 20. For a bell, how narrow it is. For a pass, the height of the peak at the
    /// cutoff. A pass or a shelf has no bump up to 0.707.
    pub q: f32,
}

/// What a band does. Gains are in decibels, from -18 to 18.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BandShape {
    /// Raises or lowers what lies around the frequency.
    Bell(f32),
    /// Raises or lowers what lies below the frequency.
    LowShelf(f32),
    /// Raises or lowers what lies above the frequency.
    HighShelf(f32),
    /// Keeps what lies below the frequency.
    LowPass,
    /// Keeps what lies above the frequency.
    HighPass,
}

/// The effect.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Equalizer {
    bands: Vec<Band>,
    gain: f64,
}

/// One band that is running.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Band {
    filter: StateVariable,
    /// How much of the input, of what lies around the frequency and of what lies below it add up to
    /// the output.
    mix: [f64; 3],
}

impl Band {
    /// A silent band. The curves are those of the "Audio EQ Cookbook" by Robert Bristow-Johnson.
    fn new(settings: BandSettings, rate: Rate) -> Self {
        let warped = warped(settings.frequency, rate);
        let damping = 1.0 / f64::from(settings.q);
        // The amplitude at half the decibels. The full gain is its square.
        let half = |decibels: f32| 10.0_f64.powf(f64::from(decibels) / 40.0);
        let (warped, damping, mix) = match settings.shape {
            BandShape::Bell(decibels) => {
                let half = half(decibels);
                // A cut then undoes a boost of the same size.
                let damping = damping / half;
                (warped, damping, [1.0, damping * (half * half - 1.0), 0.0])
            }
            BandShape::LowShelf(decibels) => {
                let half = half(decibels);
                let mix = [1.0, damping * (half - 1.0), half * half - 1.0];
                (warped / half.sqrt(), damping, mix)
            }
            BandShape::HighShelf(decibels) => {
                let half = half(decibels);
                let full = half * half;
                let mix = [full, damping * (1.0 - half) * half, 1.0 - full];
                (warped * half.sqrt(), damping, mix)
            }
            BandShape::LowPass => (warped, damping, [0.0, 0.0, 1.0]),
            BandShape::HighPass => (warped, damping, [1.0, -damping, -1.0]),
        };
        Self {
            filter: StateVariable::from_prototype(warped, damping),
            mix,
        }
    }

    fn next(&mut self, channel: usize, input: f64) -> f64 {
        let [around, below] = self.filter.step(channel, input);
        self.mix[0] * input + self.mix[1] * around + self.mix[2] * below
    }
}

impl Equalizer {
    pub(super) fn new(settings: EqualizerSettings, rate: Rate) -> Self {
        let bands = settings.bands.iter();
        Self {
            bands: bands.map(|&band| Band::new(band, rate)).collect(),
            gain: 10.0_f64.powf(f64::from(settings.trim) / 20.0),
        }
    }
}

impl Effect for Equalizer {
    fn process(&mut self, _music: &Music, audio: &mut StereoBlock) {
        for (left, right) in audio.left.iter_mut().zip(&mut audio.right) {
            let mut sample = [*left, *right].map(f64::from);
            for band in &mut self.bands {
                for (channel, sample) in sample.iter_mut().enumerate() {
                    *sample = band.next(channel, *sample);
                }
            }
            [*left, *right] = sample.map(|sample| (sample * self.gain) as f32);
        }
        for band in &mut self.bands {
            band.filter.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{PI, TAU};

    use super::*;
    use crate::{
        audio::SAMPLE_RATE,
        dsp::FLAT,
        effects::EffectSettings,
        test_sound::{noise, peak, run, sine},
    };

    const fn band(shape: BandShape, frequency: f32, q: f32) -> BandSettings {
        BandSettings {
            shape,
            frequency,
            q,
        }
    }

    /// The gain in decibels that the cookbook's analog filter has at a frequency, after the warping
    /// that a digital filter brings with it.
    fn ideal(band: BandSettings, hertz: f64) -> f64 {
        let warp = |hertz: f64| (PI * hertz / f64::from(SAMPLE_RATE)).tan();
        let x = warp(hertz) / warp(band.frequency.into());
        let q = f64::from(band.q);
        let a = |decibels: f32| 10.0_f64.powf(f64::from(decibels) / 40.0);
        // Factors of s squared, s and 1, above and below the line.
        let (scale, above, below) = match band.shape {
            BandShape::Bell(gain) => {
                let a = a(gain);
                (1.0, [1.0, a / q, 1.0], [1.0, 1.0 / (a * q), 1.0])
            }
            BandShape::LowShelf(gain) => {
                let a = a(gain);
                (a, [1.0, a.sqrt() / q, a], [a, a.sqrt() / q, 1.0])
            }
            BandShape::HighShelf(gain) => {
                let a = a(gain);
                (a, [a, a.sqrt() / q, 1.0], [1.0, a.sqrt() / q, a])
            }
            BandShape::LowPass => (1.0, [0.0, 0.0, 1.0], [1.0, 1.0 / q, 1.0]),
            BandShape::HighPass => (1.0, [1.0, 0.0, 0.0], [1.0, 1.0 / q, 1.0]),
        };
        let size =
            |[square, linear, constant]: [f64; 3]| (constant - square * x * x).hypot(linear * x);
        20.0 * (scale * size(above) / size(below)).log10()
    }

    #[test]
    fn follows_the_curves_of_the_cookbook() {
        const CURVES: [&[BandSettings]; 7] = [
            &[band(BandShape::Bell(-3.0), 700.0, 0.7)],
            &[band(BandShape::Bell(12.0), 8_000.0, 4.0)],
            &[band(BandShape::LowShelf(6.0), 200.0, FLAT)],
            &[band(BandShape::HighShelf(-6.0), 3_000.0, 1.0)],
            &[band(BandShape::LowPass, 4_500.0, 0.6)],
            &[band(BandShape::HighPass, 120.0, FLAT); 2],
            &[
                band(BandShape::HighPass, 60.0, 2.0),
                band(BandShape::LowShelf(-4.0), 300.0, FLAT),
                band(BandShape::Bell(5.0), 1_000.0, 1.0),
                band(BandShape::HighShelf(3.0), 6_000.0, FLAT),
            ],
        ];
        for bands in CURVES {
            let trim = 1.5;
            let settings = EffectSettings::Equalizer(EqualizerSettings { bands, trim });
            // A single click holds every frequency at the same level.
            let click = sine(0.0, 0.5).enumerate().map(|(index, mut block)| {
                block.left[0] = if index == 0 { 1.0 } else { 0.0 };
                block
            });
            let heard = run(settings, click);
            assert!(heard.right.iter().all(|&sample| sample == 0.0));
            for step in 0..=30 {
                let hertz = 20.0 * 1_000.0_f64.powf(f64::from(step) / 30.0);
                let turn = TAU * hertz / f64::from(SAMPLE_RATE);
                let sum = heard
                    .left
                    .iter()
                    .enumerate()
                    .fold([0.0; 2], |sum, (i, &s)| {
                        let (sin, cos) = (turn * i as f64).sin_cos();
                        [sum[0] + f64::from(s) * cos, sum[1] + f64::from(s) * sin]
                    });
                let level = 20.0 * sum[0].hypot(sum[1]).log10();
                let expected = bands.iter().map(|&band| ideal(band, hertz)).sum::<f64>();
                let expected = expected + f64::from(trim);
                assert!(
                    expected < -60.0 || (level - expected).abs() < 1e-3,
                    "{level} instead of {expected} dB at {hertz} Hz, {bands:?}"
                );
            }
        }
    }

    #[test]
    fn stays_bounded_at_extreme_settings_and_falls_silent() {
        let shapes = [18.0, -18.0].into_iter().flat_map(|gain| {
            [
                (BandShape::Bell(gain), gain),
                (BandShape::LowShelf(gain), gain),
                (BandShape::HighShelf(gain), gain),
            ]
        });
        for (shape, gain) in shapes.chain([(BandShape::LowPass, 0.0), (BandShape::HighPass, 0.0)]) {
            for (frequency, q) in [(10.0, 0.5), (10.0, 20.0), (20_000.0, 0.5), (20_000.0, 20.0)] {
                let settings = EffectSettings::Equalizer(EqualizerSettings {
                    bands: vec![band(shape, frequency, q)].leak(),
                    trim: 0.0,
                });
                let mut equalizer = settings.build(Rate::CLOCK);
                let peaks = noise(1.0, 2.0).chain(sine(0.0, 80.0)).map(|mut block| {
                    equalizer.get_mut().process(&Music::default(), &mut block);
                    peak(&[&*block.left, &*block.right].concat())
                });
                let peaks: Vec<_> = peaks.collect();
                let highest = 10.0_f32.powf(gain.max(0.0) / 20.0) * q.max(1.0);
                let loudest = peaks.iter().copied().fold(0.0, f32::max);
                assert!(loudest < 3.0 * highest, "{loudest}, {settings:?}");
                assert_eq!(peaks.last(), Some(&0.0), "{settings:?}");
            }
        }
    }
}
