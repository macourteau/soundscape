//! Sounds for tests, and measurements of what comes out.

use std::{
    f64::consts::TAU,
    fmt::Debug,
    iter,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Mutex,
    thread,
};

use crate::{
    audio::{BLOCK, Rate, SAMPLE_RATE, StereoBlock},
    chance::Chance,
    effects::{EffectChain, EffectSettings, SlotSettings},
    element::Element,
    music::Music,
};

fn blocks(seconds: f64) -> usize {
    (seconds * f64::from(SAMPLE_RATE)) as usize / BLOCK
}

/// Runs a check on every item, several at once, and fails with all those that do not pass it.
pub(crate) fn each<T: Copy + Debug + Send>(
    items: impl IntoIterator<Item = T>,
    check: impl Fn(T) + Sync,
) {
    let mut waiting: Vec<_> = items.into_iter().collect();
    waiting.reverse();
    let [waiting, failed] = [waiting, Vec::new()].map(Mutex::new);
    let next = || waiting.lock().expect("no check runs inside").pop();
    thread::scope(|scope| {
        for _ in 0..thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| {
                while let Some(item) = next() {
                    if catch_unwind(AssertUnwindSafe(|| check(item))).is_err() {
                        failed.lock().expect("no check runs inside").push(item);
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().expect("no check runs inside");
    assert!(failed.is_empty(), "it fails for {failed:?}");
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
            left: samples.into(),
            right: samples.into(),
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
            left: samples.into(),
            right: samples.into(),
        }
    })
}

/// The same sound at another level.
pub(crate) fn scaled(
    sound: impl Iterator<Item = StereoBlock>,
    gain: f32,
) -> impl Iterator<Item = StereoBlock> {
    sound.map(move |mut block| {
        let samples = block.left.iter_mut().chain(&mut block.right);
        samples.for_each(|sample| *sample *= gain);
        block
    })
}

/// Runs a sound through a new effect.
pub(crate) fn run(effect: EffectSettings, sound: impl Iterator<Item = StereoBlock>) -> Recording {
    let mut chain = EffectChain::new(&[SlotSettings::only(effect)], Rate::CLOCK);
    run_chain(&mut chain, sound)
}

/// Runs a sound through a chain of effects.
pub(crate) fn run_chain(
    chain: &mut EffectChain,
    sound: impl Iterator<Item = StereoBlock>,
) -> Recording {
    let mut heard = Recording::default();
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

/// Amplitude of the sound around one frequency. A full-scale sine has 1.
///
/// The smooth window keeps loud sound elsewhere from leaking in.
fn amplitude(samples: &[f32], hertz: f64) -> f64 {
    let turns = |hertz: f64| {
        let step = TAU * hertz / f64::from(SAMPLE_RATE);
        // Turning a point a little further is much quicker than a sine for every sample.
        let (sin, cos) = step.sin_cos();
        iter::successors(Some([1.0, 0.0]), move |[x, y]| {
            Some([x * cos - y * sin, x * sin + y * cos])
        })
    };
    let once = f64::from(SAMPLE_RATE) / samples.len() as f64;
    let mut sum = [0.0; 2];
    for ((&sample, [cos, sin]), [window, _]) in samples.iter().zip(turns(hertz)).zip(turns(once)) {
        let sample = f64::from(sample) * (1.0 - window);
        sum[0] += sample * cos;
        sum[1] += sample * sin;
    }
    2.0 * sum[0].hypot(sum[1]) / samples.len() as f64
}

/// The [`amplitude`] in decibels.
pub(crate) fn level_at(samples: &[f32], hertz: f64) -> f64 {
    20.0 * amplitude(samples, hertz).max(1e-12).log10()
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

/// What an instrument played, or what came out of an effect.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Recording {
    pub(crate) left: Vec<f32>,
    pub(crate) right: Vec<f32>,
}

impl Recording {
    pub(crate) fn peak(&self) -> f32 {
        peak(&self.left).max(peak(&self.right))
    }

    /// The largest difference between two neighbouring samples.
    pub(crate) fn steepest(&self) -> f32 {
        steepest_step(&self.left).max(steepest_step(&self.right))
    }

    /// The sharpest bend between neighbouring samples. It shows a click that is too weak to be
    /// steep.
    pub(crate) fn sharpest_bend(&self) -> f32 {
        let triples = self.left.windows(3).chain(self.right.windows(3));
        triples.fold(0.0, |bend, s| bend.max((s[0] - 2.0 * s[1] + s[2]).abs()))
    }

    /// The same with the sides exchanged, for measuring the right one.
    pub(crate) fn swapped(&self) -> Self {
        Self {
            left: self.right.clone(),
            right: self.left.clone(),
        }
    }

    /// What a single speaker plays: half of the sum of the sides.
    pub(crate) fn mono(&self) -> Self {
        let sides = self.left.iter().zip(&self.right);
        let middle: Vec<_> = sides.map(|(left, right)| (left + right) / 2.0).collect();
        Self {
            left: middle.clone(),
            right: middle,
        }
    }

    /// Share of the left side's energy that lies between two frequencies, in decibels.
    pub(crate) fn share(&self, low: f64, high: f64) -> f32 {
        let resolution = f64::from(SAMPLE_RATE) / self.left.len() as f64;
        let bins = ((high - low) / resolution) as usize;
        let band = (0..bins).map(|bin| self.amplitude(low + bin as f64 * resolution).powi(2) / 3.0);
        let all = self.left.iter().map(|s| s * s).sum::<f32>() / self.left.len() as f32;
        10.0 * (band.sum::<f32>() / all).log10()
    }

    /// This recording with another one straight after it.
    pub(crate) fn then(mut self, next: Self) -> Self {
        self.left.extend(next.left);
        self.right.extend(next.right);
        self
    }

    /// The part from one second to another.
    pub(crate) fn between(&self, start: f32, end: f32) -> Self {
        let [start, end] = [start, end].map(|time| (time * SAMPLE_RATE as f32) as usize);
        Self {
            left: self.left[start..end].to_vec(),
            right: self.right[start..end].to_vec(),
        }
    }

    /// Depth of the strongest regular change of level at 2 to 8 times per second, as a share of the
    /// level itself. Tones closer than about 60 Hz to each other would disturb it.
    pub(crate) fn tremble(&self) -> f64 {
        const RATE: usize = 32;
        let window = SAMPLE_RATE as usize / RATE;
        let power = |chunk: &[f32]| chunk.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
        let levels: Vec<_> = self.left.chunks_exact(window).map(power).collect();
        let mean = levels.iter().sum::<f64>() / levels.len() as f64;
        let depth = |hertz: f64| {
            let (mut cos, mut sin) = (0.0, 0.0);
            for (index, level) in levels.iter().enumerate() {
                let hann = 1.0 - (TAU * index as f64 / levels.len() as f64).cos();
                let angle = TAU * hertz * index as f64 / RATE as f64;
                cos += (level / mean - 1.0) * hann * angle.cos();
                sin += (level / mean - 1.0) * hann * angle.sin();
            }
            // Half, because the level is the root of the power.
            cos.hypot(sin) / levels.len() as f64
        };
        (20..=80)
            .map(|tenths| depth(f64::from(tenths) / 10.0))
            .fold(0.0, f64::max)
    }

    /// The [`tremble`](Self::tremble) of what lies above about 800 Hz. The ear hears it apart from
    /// the lows, which are so strong that they hide it from the other measurement.
    pub(crate) fn flutter(&self) -> f64 {
        let mut filters = [Biquad::high_pass(800.0), Biquad::high_pass(800.0)];
        let upper = self.left.iter().map(|&sample| {
            let filters = filters.iter_mut();
            filters.fold(f64::from(sample), |sample, filter| filter.next(sample)) as f32
        });
        Self {
            left: upper.collect(),
            right: Vec::new(),
        }
        .tremble()
    }

    /// How far the level of the tone at one frequency moves 4 to 16 times per second on the left, as
    /// a share of the level itself (root mean square). Noise around a tone does that by chance, and
    /// so quickly that [`tremble`](Self::tremble) misses most of it. Other tones have to be at least
    /// 100 Hz away.
    pub(crate) fn waver(&self, hertz: f64) -> f64 {
        const RATE: usize = 128;
        const PART: usize = 512;
        let hop = SAMPLE_RATE as usize / RATE;
        let levels: Vec<_> = self
            .left
            .windows(4 * hop)
            .step_by(hop)
            .map(|part| amplitude(part, hertz) as f32)
            .collect();
        let mean = levels.iter().sum::<f32>() / levels.len() as f32;
        let parts = levels.as_chunks::<PART>().0;
        let bins = 4 * PART / RATE..16 * PART / RATE;
        let powers = parts.iter().map(|part| {
            let moved = spectrum(&part.map(|level| level / mean - 1.0));
            moved[bins.clone()].iter().sum::<f64>()
        });
        // The spectrum shows half of the power, and its window lets 3 / 2 of it through.
        let power = powers.sum::<f64>() / parts.len() as f64;
        (2.0 / 1.5 * power).sqrt() / PART as f64
    }

    /// Amplitude of one frequency on the left, averaged over the whole recording.
    pub(crate) fn amplitude(&self, hertz: f64) -> f32 {
        amplitude(&self.left, hertz) as f32
    }

    /// Loudness in LUFS over the whole recording, without gates (ITU-R BS.1770).
    pub(crate) fn loudness(&self) -> f32 {
        in_lufs(&self.weighted_powers(&Self::loudness_filters()))
    }

    /// Loudness in LUFS of the loudest part of 0.4 s. It compares strikes that ring for different
    /// times.
    pub(crate) fn loudest(&self) -> f32 {
        const PART: usize = 2 * SAMPLE_RATE as usize / 5;
        let powers = self.weighted_powers(&Self::loudness_filters());
        let parts = powers.windows(PART).step_by(PART / 8).map(in_lufs);
        parts.fold(f32::MIN, f32::max)
    }

    fn loudness_filters() -> [Biquad; 2] {
        [
            Biquad::new(
                [1.535_124_9, -2.691_696_2, 1.198_392_8],
                [-1.690_659_3, 0.732_480_8],
            ),
            Biquad::new([1.0, -2.0, 1.0], [-1.990_047_5, 0.990_072_3]),
        ]
    }

    /// Level in decibels with the A-weighting, which is close to the ear at a low volume. The lows
    /// then count for much less than in [`loudness`](Self::loudness).
    pub(crate) fn a_weighted(&self) -> f32 {
        let powers = self.weighted_powers(&[
            Biquad::high_pass(20.6),
            Biquad::high_pass(20.6),
            Biquad::high_pass(107.7),
            Biquad::high_pass(737.9),
            Biquad::low_pass(12_194.0),
            Biquad::low_pass(12_194.0),
        ]);
        // The weighting leaves 1 kHz as it is, where the filters take 2 dB.
        (10.0 * mean(&powers).log10() + 2.0) as f32
    }

    /// Power of every sample behind these filters, both sides together.
    fn weighted_powers(&self, filters: &[Biquad]) -> Vec<f64> {
        let mut sides = [filters.to_vec(), filters.to_vec()];
        let samples = self.left.iter().zip(&self.right);
        let power = samples.map(|(&left, &right)| {
            let weighted = [left, right]
                .into_iter()
                .zip(&mut sides)
                .map(|(sample, filters)| {
                    let filters = filters.iter_mut();
                    filters.fold(f64::from(sample), |sample, filter| filter.next(sample))
                });
            weighted.map(|sample| sample * sample).sum()
        });
        power.collect()
    }
}

fn mean(powers: &[f64]) -> f64 {
    powers.iter().sum::<f64>() / powers.len() as f64
}

fn in_lufs(powers: &[f64]) -> f32 {
    (10.0 * mean(powers).log10() - 0.691) as f32
}

#[derive(Clone)]
struct Biquad {
    ahead: [f64; 3],
    back: [f64; 2],
    state: [f64; 2],
}

impl Biquad {
    const fn new(ahead: [f64; 3], back: [f64; 2]) -> Self {
        Self {
            ahead,
            back,
            state: [0.0; 2],
        }
    }

    /// A gentle low-pass: 6 dB per octave.
    fn low_pass(hertz: f64) -> Self {
        let corner = (TAU / 2.0 * hertz / f64::from(SAMPLE_RATE)).tan();
        let gain = corner / (1.0 + corner);
        Self::new([gain, gain, 0.0], [(corner - 1.0) / (corner + 1.0), 0.0])
    }

    /// A gentle high-pass: 6 dB per octave.
    fn high_pass(hertz: f64) -> Self {
        let Self { ahead, back, .. } = Self::low_pass(hertz);
        Self::new([1.0 - ahead[0], -(1.0 - ahead[0]), 0.0], back)
    }

    fn next(&mut self, input: f64) -> f64 {
        let output = self.ahead[0] * input + self.state[0];
        self.state[0] = self.ahead[1] * input - self.back[0] * output + self.state[1];
        self.state[1] = self.ahead[2] * input - self.back[1] * output;
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waver_shows_the_depth_of_a_quick_change_of_level_only() {
        let depth = |rate: f64| {
            let left = (0..10 * SAMPLE_RATE).map(|at| {
                let angle = TAU * f64::from(at) / f64::from(SAMPLE_RATE);
                ((angle * 440.0).sin() * (1.0 + 0.1 * (angle * rate).sin())) as f32
            });
            let heard = Recording {
                left: left.collect(),
                right: Vec::new(),
            };
            heard.waver(440.0)
        };
        // The root of the mean square of a sine is 0.71 of its height.
        assert!((depth(8.0) - 0.071).abs() < 0.004, "{}", depth(8.0));
        assert!(depth(1.0) < 0.002, "{}", depth(1.0));
    }

    #[test]
    fn a_weighting_follows_the_standard() {
        // Values of IEC 61672-1. A full-scale sine in both channels has 0 dB.
        for (hertz, expected) in [
            (50.0, -30.2),
            (100.0, -19.1),
            (1_000.0, 0.0),
            (4_000.0, 1.0),
        ] {
            let mut heard = Recording::default();
            for block in sine(hertz, 1.0) {
                heard.left.extend(block.left);
                heard.right.extend(block.right);
            }
            let level = heard.a_weighted();
            assert!((level - expected).abs() < 0.3, "{hertz} Hz: {level}");
        }
    }
}
