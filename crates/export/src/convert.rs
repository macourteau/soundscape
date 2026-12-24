//! Conversion of finished audio to the sample rate of a file.

use std::{array, f64::consts::PI, iter, sync::Arc};

use soundscape_engine::audio::SAMPLE_RATE;

/// How many samples per second an audio file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate(pub(crate) u32);

impl Rate {
    /// The rate of the engine. Files at this rate hold its samples unchanged.
    pub const ENGINE: Self = Self(SAMPLE_RATE);

    /// The rates that a file can have, lowest first.
    pub const ALL: [Self; 6] = [
        Self(44_100),
        Self::ENGINE,
        Self(88_200),
        Self(96_000),
        Self(176_400),
        Self(192_000),
    ];

    /// Samples per second.
    #[must_use]
    pub const fn hertz(self) -> u32 {
        self.0
    }
}

/// The share of the band that passes unchanged: up to 20.07 kHz in a file at 44.1 kHz, and up to
/// 21.84 kHz at the higher rates. The rest is needed to fade out.
const PASSED: f64 = 0.91;

/// How far the low-pass lowers what lies beyond the band, in dB.
const ATTENUATION: f64 = 126.0;

/// The number of taps is a multiple of this, so that [`dot`] leaves none out.
const LANES: usize = 8;

/// Converts the sound of one file from the rate of the engine to another.
///
/// Every sample of the output is the sum of the input around its moment, weighted by a low-pass (a
/// sinc in a Kaiser window). The ratio of the rates is a fraction, so there are only `up` different
/// places between two samples of the input, and the weights of each are computed in advance. Places
/// are counted in whole numbers and never drift. The output is not late: its first sample lies on
/// the first one of the input.
#[derive(Clone)]
pub(crate) struct Converter {
    rate: Rate,
    /// Moving on by `down` places of `1 / up` of a sample leads to the next sample of the output.
    up: usize,
    down: usize,
    taps: usize,
    /// The weights, `taps` for each place. Clones share them.
    weights: Arc<[f32]>,
    /// The input that is still needed, for each channel.
    input: [Vec<f32>; 2],
    /// Where the weights for the next sample of the output begin, in places from the start of
    /// `input`.
    place: usize,
}

impl Converter {
    /// Prepares the conversion to this rate. There is none to the rate of the engine.
    pub(crate) fn new(rate: Rate) -> Option<Self> {
        if rate == Rate::ENGINE {
            return None;
        }
        let common = greatest_common_divisor(SAMPLE_RATE, rate.0);
        let up = (rate.0 / common) as usize;
        let down = (SAMPLE_RATE / common) as usize;

        // The usual formulas for a Kaiser window. Frequencies are in cycles per sample of the input.
        let stop = f64::from(rate.0.min(SAMPLE_RATE)) / 2.0 / f64::from(SAMPLE_RATE);
        let pass = PASSED * stop;
        let cutoff = f64::midpoint(pass, stop);
        let beta = 0.1102 * (ATTENUATION - 8.7);
        let taps = (ATTENUATION - 7.95) / (2.285 * 2.0 * PI * (stop - pass));
        let taps = (taps.ceil() as usize + 1).next_multiple_of(LANES);
        let half = taps / 2;

        let weights = (0..up).flat_map(|place| {
            let weights = (0..taps).map(|tap| {
                let distance = place as f64 / up as f64 + (half - 1) as f64 - tap as f64;
                let share = distance / half as f64;
                let window = bessel(beta * (1.0 - share * share).sqrt());
                sinc(2.0 * cutoff * distance) * window
            });
            let weights: Vec<_> = weights.collect();
            // A constant stays the same at every place.
            let sum: f64 = weights.iter().sum();
            weights.into_iter().map(move |weight| (weight / sum) as f32)
        });
        Some(Self {
            rate,
            up,
            down,
            taps,
            weights: weights.collect(),
            // Silence before the start, so that the weights are centered on the first sample.
            input: array::from_fn(|_| vec![0.0; half - 1]),
            place: 0,
        })
    }

    pub(crate) const fn rate(&self) -> Rate {
        self.rate
    }

    /// Adds input and returns the output that it completes.
    pub(crate) fn convert(&mut self, frames: &[[f32; 2]]) -> Vec<[f32; 2]> {
        for (channel, input) in self.input.iter_mut().enumerate() {
            input.extend(frames.iter().map(|frame| frame[channel]));
        }
        let mut output = Vec::with_capacity(frames.len() * self.up / self.down + 1);
        while self.place / self.up + self.taps <= self.input[0].len() {
            let weights = &self.weights[self.place % self.up * self.taps..][..self.taps];
            let from = self.place / self.up;
            let input = self.input.each_ref();
            output.push(input.map(|input| dot(&input[from..], weights)));
            self.place += self.down;
        }
        for input in &mut self.input {
            input.drain(..self.place / self.up);
        }
        self.place %= self.up;
        output
    }

    /// Returns the rest of the output, up to the end of the input.
    pub(crate) fn finish(&mut self) -> Vec<[f32; 2]> {
        // With this much silence, the last weights are centered on the last sample.
        self.convert(&vec![[0.0; 2]; self.taps / 2])
    }
}

const fn greatest_common_divisor(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        greatest_common_divisor(b, a % b)
    }
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// The modified Bessel function of the first kind and order zero, which shapes a Kaiser window.
fn bessel(x: f64) -> f64 {
    let terms = iter::successors(Some((1.0, 1.0)), |&(index, term): &(f64, f64)| {
        let factor = x / 2.0 / index;
        Some((index + 1.0, term * factor * factor))
    });
    // For the values used here, what follows is too small to count.
    terms.take(50).map(|(_, term)| term).sum()
}

/// Adds up the weighted samples. In lanes, which the compiler turns into vectors.
fn dot(samples: &[f32], weights: &[f32]) -> f32 {
    let samples = samples.as_chunks::<LANES>().0;
    let mut lanes = [0.0; LANES];
    for (samples, weights) in samples.iter().zip(weights.as_chunks::<LANES>().0) {
        for (lane, (sample, weight)) in lanes.iter_mut().zip(samples.iter().zip(weights)) {
            *lane += sample * weight;
        }
    }
    lanes.iter().sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn others() -> impl Iterator<Item = Rate> {
        Rate::ALL.into_iter().filter(|&rate| rate != Rate::ENGINE)
    }

    /// Converts all of the input, handed over in chunks.
    fn converted(rate: Rate, input: &[[f32; 2]], chunk: usize) -> Vec<[f32; 2]> {
        let mut converter = Converter::new(rate).expect("another rate");
        let chunks = input.chunks(chunk);
        let mut output: Vec<_> = chunks.flat_map(|chunk| converter.convert(chunk)).collect();
        output.extend(converter.finish());
        output
    }

    /// 0.2 seconds of a sine on the left and of a quieter cosine on the right.
    fn sines(frequency: f64) -> Vec<[f32; 2]> {
        let frame = |index| {
            let turns = frequency * f64::from(index) / f64::from(SAMPLE_RATE);
            let (sine, cosine) = (2.0 * PI * turns).sin_cos();
            [(0.5 * sine) as f32, (0.25 * cosine) as f32]
        };
        (0..SAMPLE_RATE / 5).map(frame).collect()
    }

    fn decibels(ratio: f64) -> f64 {
        20.0 * ratio.log10()
    }

    #[test]
    fn sound_in_the_band_keeps_its_level_and_its_moment_and_nothing_is_added() {
        for rate in others() {
            let band = f64::from(rate.0.min(SAMPLE_RATE)) / 2.0;
            for share in [0.002, 0.1, 0.45, 0.8, PASSED] {
                // The middle tenth of a second holds a whole number of periods.
                let frequency = (share * band / 10.0).floor() * 10.0;
                let output = converted(rate, &sines(frequency), 128);
                let tenth = rate.0 as usize / 10;
                let middle = || (tenth / 2..).zip(&output[tenth / 2..][..tenth]);
                for (channel, level) in [0.5, 0.25].into_iter().enumerate() {
                    let waves = |index: usize| {
                        let turns = frequency * index as f64 / f64::from(rate.0);
                        let (sine, cosine) = (2.0 * PI * turns).sin_cos();
                        // What went into this channel, and the same a quarter of a turn away.
                        [[sine, cosine], [cosine, sine]][channel]
                    };
                    let mut found = [0.0; 2];
                    for (index, frame) in middle() {
                        for (found, wave) in found.iter_mut().zip(waves(index)) {
                            *found += 2.0 * wave * f64::from(frame[channel]) / tenth as f64;
                        }
                    }
                    let rest = middle().map(|(index, frame)| {
                        let [with, across] = waves(index);
                        let sine = found[0] * with + found[1] * across;
                        (f64::from(frame[channel]) - sine).powi(2)
                    });
                    let rest = (2.0 * rest.sum::<f64>() / tenth as f64).sqrt();

                    let (change, rest) = (decibels(found[0] / level), decibels(rest / level));
                    let turned = found[1].atan2(found[0]) / (2.0 * PI);
                    let case = format!("{frequency} Hz at {rate:?}");
                    assert!(change.abs() < 0.001, "{case}: {change} dB");
                    assert!(turned.abs() < 1e-5, "{case}: {turned} of a turn");
                    assert!(rest < -125.0, "{case}: {rest} dB of something else");
                }
            }
        }
    }

    #[test]
    fn sound_beyond_the_band_does_not_fold_back() {
        for frequency in [22_060.0, 22_500.0, 23_200.0, 23_900.0] {
            let output = converted(Rate(44_100), &sines(frequency), 128);
            // Where the sine begins and ends, it is more than a sine.
            let middle = output[2_205..][..4_410].as_flattened();
            let peak = middle.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
            let level = decibels(f64::from(peak) / 0.5);
            assert!(level < -120.0, "{frequency} Hz: {level} dB");
        }
    }

    #[test]
    fn output_has_the_exact_length_and_does_not_depend_on_the_chunks() {
        let sound = sines(997.0);
        for rate in others() {
            for length in [0, 1, 127, 128, 160, 9_599] {
                let output = converted(rate, &sound[..length], 128);
                let exact = (length as u64 * u64::from(rate.0)).div_ceil(SAMPLE_RATE.into());
                assert_eq!(output.len() as u64, exact, "{length} at {rate:?}");
                let other = converted(rate, &sound[..length], 100);
                assert!(output == other, "{length} at {rate:?}");
            }
        }
    }
}
