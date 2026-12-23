//! Sounds for tests, and measurements of what comes out.

use std::f64::consts::TAU;

use crate::{
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    chance::Chance,
    effects::{EffectChain, EffectSettings, SlotSettings},
    element::Element,
    music::Music,
};

fn blocks(seconds: f64) -> usize {
    (seconds * f64::from(SAMPLE_RATE)) as usize / BLOCK
}

/// A full-scale sine in both channels.
pub(crate) fn sine(frequency: f64, seconds: f64) -> impl Iterator<Item = StereoBlock> {
    let sample = move |at: usize| {
        let cycles = frequency * at as f64 / f64::from(SAMPLE_RATE);
        (cycles.fract() * TAU).sin() as f32
    };
    (0..blocks(seconds)).map(move |block| {
        let samples = std::array::from_fn(|i| sample(block * BLOCK + i));
        StereoBlock {
            left: samples,
            right: samples,
        }
    })
}

/// White noise in both channels, evenly distributed up to `peak`.
pub(crate) fn noise(peak: f32, seconds: f64) -> impl Iterator<Item = StereoBlock> {
    let sample = move |at: usize| {
        let draw = Chance::new(1).draw(Element::Noise, at as u64, "noise") >> 40;
        (draw as f32 / (1 << 23) as f32 - 1.0) * peak
    };
    (0..blocks(seconds)).map(move |block| {
        let samples = std::array::from_fn(|i| sample(block * BLOCK + i));
        StereoBlock {
            left: samples,
            right: samples,
        }
    })
}

/// The same sound at another level.
pub(crate) fn scaled(
    sound: impl Iterator<Item = StereoBlock>,
    gain: f32,
) -> impl Iterator<Item = StereoBlock> {
    sound.map(move |block| StereoBlock {
        left: block.left.map(|sample| sample * gain),
        right: block.right.map(|sample| sample * gain),
    })
}

/// What came out of an effect.
pub(crate) struct Heard {
    pub(crate) left: Vec<f32>,
    pub(crate) right: Vec<f32>,
}

impl Heard {
    pub(crate) fn peak(&self) -> f32 {
        peak(&self.left).max(peak(&self.right))
    }
}

/// Runs a sound through a new effect.
pub(crate) fn run(effect: EffectSettings, sound: impl Iterator<Item = StereoBlock>) -> Heard {
    let mut chain = EffectChain::new(&[SlotSettings::only(effect)]);
    run_chain(&mut chain, sound)
}

/// Runs a sound through a chain of effects.
pub(crate) fn run_chain(
    chain: &mut EffectChain,
    sound: impl Iterator<Item = StereoBlock>,
) -> Heard {
    let mut heard = Heard {
        left: Vec::new(),
        right: Vec::new(),
    };
    for mut block in sound {
        chain.process(&Music::default(), &mut block);
        heard.left.extend(block.left);
        heard.right.extend(block.right);
    }
    heard
}

/// The largest absolute sample value. A sample that is not a number counts as infinite.
pub(crate) fn peak(samples: &[f32]) -> f32 {
    let size = |s: &f32| if s.is_nan() { f32::INFINITY } else { s.abs() };
    samples.iter().map(size).fold(0.0, f32::max)
}

/// The largest difference between two neighbouring samples.
pub(crate) fn steepest_step(samples: &[f32]) -> f32 {
    let steps = samples.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

/// Level of the sound around one frequency, in decibels. A full-scale sine is at 0.
///
/// The smooth window keeps loud sound elsewhere from leaking in.
pub(crate) fn level_at(samples: &[f32], frequency: f64) -> f64 {
    let mut sum = [0.0; 2];
    for (i, &sample) in samples.iter().enumerate() {
        let window = 1.0 - (TAU * i as f64 / samples.len() as f64).cos();
        let angle = (frequency * i as f64 / f64::from(SAMPLE_RATE)).fract() * TAU;
        sum[0] += f64::from(sample) * window * angle.cos();
        sum[1] += f64::from(sample) * window * angle.sin();
    }
    let amplitude = 2.0 * sum[0].hypot(sum[1]) / samples.len() as f64;
    20.0 * amplitude.max(1e-12).log10()
}

/// Power at every multiple of [`SAMPLE_RATE`] / `samples.len()`, up to half the sample rate, with
/// the same window as [`level_at`]. The number of samples must be a power of two.
pub(crate) fn spectrum(samples: &[f32]) -> Vec<f64> {
    let length = samples.len();
    let windowed = samples.iter().enumerate().map(|(i, &sample)| {
        let window = 1.0 - (TAU * i as f64 / length as f64).cos();
        [f64::from(sample) * window, 0.0]
    });
    let bins = transform(&windowed.collect::<Vec<_>>());
    let half = bins[..length / 2].iter();
    half.map(|[re, im]| re * re + im * im).collect()
}

/// The discrete Fourier transform of a power of two of complex numbers.
fn transform(input: &[[f64; 2]]) -> Vec<[f64; 2]> {
    if input.len() == 1 {
        return input.to_vec();
    }
    let every_second = |start| input.iter().skip(start).step_by(2).copied();
    let even = transform(&every_second(0).collect::<Vec<_>>());
    let odd = transform(&every_second(1).collect::<Vec<_>>());
    let half = input.len() / 2;
    let mut output = vec![[0.0; 2]; input.len()];
    for (k, ([a, b], [c, d])) in even.into_iter().zip(odd).enumerate() {
        let (sin, cos) = (-TAU * k as f64 / input.len() as f64).sin_cos();
        let (re, im) = (c * cos - d * sin, c * sin + d * cos);
        output[k] = [a + re, b + im];
        output[k + half] = [a - re, b - im];
    }
    output
}
