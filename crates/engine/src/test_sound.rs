use std::{
    f64::consts::TAU,
    fmt::Debug,
    iter,
    ops::Range,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Mutex,
    thread,
};

use crate::{
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    chance::Chance,
    element::Element,
};

fn blocks(seconds: f64) -> usize {
    (seconds * f64::from(SAMPLE_RATE)) as usize / BLOCK
}

/// Runs a check on every item, several at once, and fails with all those that do not pass it.
pub fn each<T: Copy + Debug + Send>(items: impl IntoIterator<Item = T>, check: impl Fn(T) + Sync) {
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
pub fn sine(frequency: f64, seconds: f64) -> impl Iterator<Item = StereoBlock> {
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
pub fn noise(peak: f32, seconds: f64) -> impl Iterator<Item = StereoBlock> {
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
pub fn scaled(
    sound: impl Iterator<Item = StereoBlock>,
    gain: f32,
) -> impl Iterator<Item = StereoBlock> {
    sound.map(move |mut block| {
        let samples = block.left.iter_mut().chain(&mut block.right);
        samples.for_each(|sample| *sample *= gain);
        block
    })
}

/// The largest absolute sample value. A sample that is not a number counts as infinite.
pub fn peak(samples: &[f32]) -> f32 {
    let size = |s: &f32| if s.is_nan() { f32::INFINITY } else { s.abs() };
    samples.iter().map(size).fold(0.0, f32::max)
}

/// The largest difference between two neighbouring samples.
pub fn steepest_step(samples: &[f32]) -> f32 {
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
pub fn level_at(samples: &[f32], hertz: f64) -> f64 {
    20.0 * amplitude(samples, hertz).max(1e-12).log10()
}

/// Power at every multiple of [`SAMPLE_RATE`] / `samples.len()`, up to half the sample rate, with
/// the same window as [`level_at`]. The number of samples must be a power of two.
pub fn spectrum(samples: &[f32]) -> Vec<f64> {
    let length = samples.len();
    let windowed = samples.iter().enumerate().map(|(i, &sample)| {
        let window = 1.0 - (TAU * i as f64 / length as f64).cos();
        [f64::from(sample) * window, 0.0]
    });
    let bins = transform(&windowed.collect::<Vec<_>>());
    let half = bins[..length / 2].iter();
    half.map(|[re, im]| re * re + im * im).collect()
}

/// How far values that follow each other at a rate per second swing at some frequencies, as a root
/// mean square.
#[must_use]
pub fn swing(values: &[f32], rate: usize, hertz: Range<f64>) -> f64 {
    let length = 1 << values.len().ilog2();
    let powers = spectrum(&values[values.len() - length..]);
    let bin = |hertz: f64| (hertz * length as f64 / rate as f64) as usize;
    let sum: f64 = powers[bin(hertz.start)..bin(hertz.end)].iter().sum();
    // The window has a mean square of 1.5, and the other half of the bins mirrors this one.
    (2.0 * sum / 1.5).sqrt() / length as f64
}

/// The [`spectrum`] of the mean power of two sides, for the price of one.
pub fn stereo_spectrum(sides: [&[f32]; 2]) -> Vec<f64> {
    let length = sides[0].len();
    let pairs = sides[0].iter().zip(sides[1]).enumerate();
    let windowed = pairs.map(|(i, (&left, &right))| {
        let window = 1.0 - (TAU * i as f64 / length as f64).cos();
        [left, right].map(|sample| f64::from(sample) * window)
    });
    // One side is the real part and the other the imaginary one. The two halves of the result hold
    // their sum and their difference.
    let bins = transform(&windowed.collect::<Vec<_>>());
    let power = |at: usize| {
        bins[at % length]
            .iter()
            .map(|part| part * part)
            .sum::<f64>()
    };
    let half = 0..length / 2;
    half.map(|bin| (power(bin) + power(length - bin)) / 4.0)
        .collect()
}

/// The discrete Fourier transform of a power of two of complex numbers.
fn transform(input: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let half = input.len() / 2;
    let turn = |k| (-TAU * k as f64 / input.len() as f64).sin_cos();
    let turns: Vec<_> = (0..half).map(turn).collect();
    let mut output = vec![[0.0; 2]; input.len()];
    transform_every(1, input, &turns, &mut output);
    output
}

/// Transforms every so many numbers of the input. `turns` holds the first half of a turn in as many
/// steps as the whole input has numbers, as sines and cosines.
fn transform_every(
    stride: usize,
    input: &[[f64; 2]],
    turns: &[(f64, f64)],
    output: &mut [[f64; 2]],
) {
    if output.len() == 1 {
        output[0] = input[0];
        return;
    }
    let (even, odd) = output.split_at_mut(output.len() / 2);
    transform_every(stride * 2, input, turns, even);
    transform_every(stride * 2, &input[stride..], turns, odd);
    let turns = turns.iter().step_by(stride);
    for ((even, odd), (sin, cos)) in even.iter_mut().zip(odd).zip(turns) {
        let ([a, b], [c, d]) = (*even, *odd);
        let (re, im) = (c * cos - d * sin, c * sin + d * cos);
        *even = [a + re, b + im];
        *odd = [a - re, b - im];
    }
}

/// What an instrument played, or what came out of an effect.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Recording {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Recording {
    pub const EMPTY: Self = Self {
        left: Vec::new(),
        right: Vec::new(),
    };

    pub fn peak(&self) -> f32 {
        peak(&self.left).max(peak(&self.right))
    }

    /// The largest difference between two neighbouring samples.
    pub fn steepest(&self) -> f32 {
        steepest_step(&self.left).max(steepest_step(&self.right))
    }

    /// The sharpest bend between neighbouring samples. It shows a click that is too weak to be
    /// steep.
    pub fn sharpest_bend(&self) -> f32 {
        let triples = self.left.windows(3).chain(self.right.windows(3));
        triples.fold(0.0, |bend, s| bend.max((s[0] - 2.0 * s[1] + s[2]).abs()))
    }

    /// The same with the sides exchanged, for measuring the right one.
    pub fn swapped(&self) -> Self {
        Self {
            left: self.right.clone(),
            right: self.left.clone(),
        }
    }

    /// What a single speaker plays: half of the sum of the sides.
    pub fn mono(&self) -> Self {
        let sides = self.left.iter().zip(&self.right);
        let middle: Vec<_> = sides.map(|(left, right)| (left + right) / 2.0).collect();
        Self {
            left: middle.clone(),
            right: middle,
        }
    }

    /// Share of the left side's energy that lies between two frequencies, in decibels.
    pub fn share(&self, low: f64, high: f64) -> f32 {
        let resolution = f64::from(SAMPLE_RATE) / self.left.len() as f64;
        let bins = ((high - low) / resolution) as usize;
        let band = (0..bins).map(|bin| self.amplitude(low + bin as f64 * resolution).powi(2) / 3.0);
        let all = self.left.iter().map(|s| s * s).sum::<f32>() / self.left.len() as f32;
        10.0 * (band.sum::<f32>() / all).log10()
    }

    /// This recording with another one straight after it.
    pub fn then(mut self, next: Self) -> Self {
        self.left.extend(next.left);
        self.right.extend(next.right);
        self
    }

    /// All the blocks of a sound one after the other.
    pub fn of(sound: impl Iterator<Item = StereoBlock>) -> Self {
        let mut heard = Self::EMPTY;
        sound.for_each(|block| heard.push(&block));
        heard
    }

    /// The whole blocks of the recording.
    pub fn blocks(&self) -> impl Iterator<Item = StereoBlock> {
        let sides = [&self.left, &self.right].map(|side| side.as_chunks::<BLOCK>().0.iter());
        let [left, right] = sides;
        left.zip(right).map(|(left, right)| StereoBlock {
            left: left.into(),
            right: right.into(),
        })
    }

    /// Adds a block at the end.
    pub fn push(&mut self, block: &StereoBlock) {
        self.left.extend_from_slice(&block.left);
        self.right.extend_from_slice(&block.right);
    }

    /// Some of the samples.
    pub fn samples(&self, range: Range<usize>) -> Self {
        Self {
            left: self.left[range.clone()].to_vec(),
            right: self.right[range].to_vec(),
        }
    }

    /// The part from one second to another.
    pub fn between(&self, start: f32, end: f32) -> Self {
        let [start, end] = [start, end].map(|time| (time * SAMPLE_RATE as f32) as usize);
        self.samples(start..end)
    }

    /// Depth of the strongest regular change of level at 2 to 8 times per second, as a share of the
    /// level itself. Tones closer than about 60 Hz to each other would disturb it.
    pub fn tremble(&self) -> f64 {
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

    /// The level and phase of the left side around one frequency, `rate` times per second: points
    /// whose distance from the middle is the amplitude. Anything 20 Hz away or more is left out.
    pub fn course(&self, hertz: f64, rate: usize) -> Vec<[f64; 2]> {
        const WINDOW: usize = SAMPLE_RATE as usize / 10;
        let hop = SAMPLE_RATE as usize / rate;
        let window: Vec<_> = (0..WINDOW)
            .map(|at| (1.0 - (TAU * at as f64 / WINDOW as f64).cos()) * 2.0 / WINDOW as f64)
            .collect();
        let step = TAU * hertz / f64::from(SAMPLE_RATE);
        let (turn_y, turn_x) = step.sin_cos();
        let parts = self.left.windows(WINDOW).step_by(hop).enumerate();
        parts
            .map(|(part, samples)| {
                let (mut y, mut x) = (step * (part * hop) as f64).sin_cos();
                let mut sum = [0.0; 2];
                for (&sample, window) in samples.iter().zip(&window) {
                    let sample = f64::from(sample) * window;
                    sum[0] += sample * x;
                    sum[1] -= sample * y;
                    (x, y) = (x * turn_x - y * turn_y, x * turn_y + y * turn_x);
                }
                sum
            })
            .collect()
    }

    /// What the thirds of an octave of the left side do over time.
    pub fn levels_in_bands(&self) -> Bands {
        const LENGTH: usize = 4096;
        let mut levels = vec![Vec::new(); 18];
        let hop = SAMPLE_RATE as usize / Bands::RATE;
        for samples in self.left.windows(LENGTH).step_by(hop) {
            let mut powers = vec![0.0; levels.len()];
            for (bin, power) in spectrum(samples).into_iter().enumerate().skip(1) {
                let hertz = bin as f64 * f64::from(SAMPLE_RATE) / LENGTH as f64;
                let band = ((hertz / 100.0).log2() * 3.0).floor();
                if (0.0..powers.len() as f64).contains(&band) {
                    powers[band as usize] += power;
                }
            }
            for (levels, power) in levels.iter_mut().zip(powers) {
                levels.push(power);
            }
        }
        Bands(levels)
    }

    /// The [`tremble`](Self::tremble) of what lies above about 800 Hz. The ear hears it apart from
    /// the lows, which are so strong that they hide it from the other measurement.
    pub fn flutter(&self) -> f64 {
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
    pub fn waver(&self, hertz: f64) -> f64 {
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
    pub fn amplitude(&self, hertz: f64) -> f32 {
        amplitude(&self.left, hertz) as f32
    }

    /// How loud the ear finds each third of an octave from 40 Hz, about.
    pub fn colors(&self) -> [f64; 30] {
        const LENGTH: usize = 1 << 14;
        let mut powers = [0.0; 30];
        for part in self.left.as_chunks::<LENGTH>().0.iter().step_by(4) {
            for (bin, power) in spectrum(part).into_iter().enumerate() {
                let hertz = bin as f64 * f64::from(SAMPLE_RATE) / LENGTH as f64;
                let third = ((hertz / 40.0).log2() * 3.0).floor();
                if (0.0..30.0).contains(&third) {
                    powers[third as usize] += power;
                }
            }
        }
        powers.map(|power| power.powf(0.23))
    }

    /// Loudness in LUFS over the whole recording, without gates (ITU-R BS.1770).
    pub fn loudness(&self) -> f32 {
        in_lufs(&self.weighted_powers(&Self::loudness_filters()))
    }

    /// Loudness in LUFS of the loudest part of 0.4 s. It compares strikes that ring for different
    /// times.
    pub fn loudest(&self) -> f32 {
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

    /// Level in decibels with the A-weighting, which is close to the [`ear`] at a low volume. The lows
    /// then count for much less than in [`loudness`](Self::loudness).
    pub fn a_weighted(&self) -> f32 {
        let lows = EAR_HIGH_PASSES.map(Biquad::high_pass);
        let highs = EAR_LOW_PASSES.map(Biquad::low_pass);
        let powers = self.weighted_powers(&[&lows[..], &highs].concat());
        (10.0 * (mean(&powers) * EAR_GAIN.powi(2)).log10()) as f32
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

/// The A-weighting of IEC 61672-1 is a row of gentle filters with these corners, in hertz.
const EAR_HIGH_PASSES: [f64; 4] = [20.6, 20.6, 107.7, 737.9];
const EAR_LOW_PASSES: [f64; 2] = [12_194.0; 2];
/// It leaves 1 kHz as it is, where the filters take 2 dB.
const EAR_GAIN: f64 = 1.2589;

/// How differently two sounds are colored, from 0 to 2.
pub fn distance(a: &[f64; 30], b: &[f64; 30]) -> f64 {
    let apart: f64 = a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum();
    2.0 * apart / a.iter().chain(b).sum::<f64>()
}

/// How loud a tone is to the ear at a low volume compared with one at 1 kHz: the A-weighting as a
/// factor.
pub fn ear(hertz: f64) -> f64 {
    let lows = EAR_HIGH_PASSES.map(|corner| hertz / hertz.hypot(corner));
    let highs = EAR_LOW_PASSES.map(|corner| corner / hertz.hypot(corner));
    lows.iter().chain(&highs).product::<f64>() * EAR_GAIN
}

/// Powers of the thirds of an octave from 100 Hz to 6 kHz, [`RATE`](Self::RATE) times per second.
pub struct Bands(pub Vec<Vec<f64>>);

impl Bands {
    const RATE: usize = 40;

    pub fn means(&self) -> impl Iterator<Item = f64> {
        self.0.iter().map(|powers| mean(powers))
    }

    /// Depth of the strongest regular change of level between two rates, in any band that is at
    /// most 30 dB below the loudest one. It counts for less in a weak band, because strong ones
    /// hide it from the ear.
    pub fn waver(&self, slowest: f64, fastest: f64) -> f64 {
        let loudest = self.means().fold(0.0, f64::max);
        let depth = |levels: &[f64], mean: f64, hertz: f64| {
            let (mut cos, mut sin) = (0.0, 0.0);
            for (at, level) in levels.iter().enumerate() {
                let hann = 1.0 - (TAU * at as f64 / levels.len() as f64).cos();
                let (y, x) = (TAU * hertz * at as f64 / Self::RATE as f64).sin_cos();
                cos += (level / mean - 1.0) * hann * x;
                sin += (level / mean - 1.0) * hann * y;
            }
            cos.hypot(sin) / levels.len() as f64
        };
        let steps = ((fastest - slowest) * 10.0) as usize;
        let bands = self.0.iter().zip(self.means());
        let bands = bands.filter(|(_, mean)| *mean > loudest / 1000.0);
        let depths = bands.flat_map(|(levels, mean)| {
            let share = (mean / loudest).powf(0.25);
            let rates = (0..=steps).map(move |step| slowest + step as f64 / 10.0);
            rates.map(move |hertz| share * depth(levels, mean, hertz))
        });
        depths.fold(0.0, f64::max)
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
            let level = Recording::of(sine(hertz, 1.0)).a_weighted();
            assert!((level - expected).abs() < 0.3, "{hertz} Hz: {level}");
            let level = 20.0 * ear(hertz).log10();
            assert!(
                (level - f64::from(expected)).abs() < 0.1,
                "{hertz} Hz: {level}"
            );
        }
    }
}
