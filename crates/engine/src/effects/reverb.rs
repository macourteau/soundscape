//! A dark, dense, long reverb that keeps moving slowly.
//!
//! The sound is first spread over 16 delay lines of different lengths. It then goes around a loop
//! of two more sets of lines, short and long, and all lines are mixed after every set. Within a
//! tenth of a second, one sound has become thousands of scattered copies. The mixes keep the energy
//! exactly, so only the damping decides how long the sound lasts, and no setting can make it grow.
//!
//! Lines of fixed length would ring at fixed frequencies. Slowly turning pairs of lines into each
//! other keeps those frequencies moving. The delays themselves never move, which would bend the
//! pitch of long notes.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{
    audio::{BLOCK, SAMPLE_RATE, StereoBlock, flush},
    dsp::{FixedDelay, HALF_BLOCK, HALF_RATE, HalfBlock, HalfRate},
    music::Music,
};

/// Delay lines side by side.
const LINES: usize = 16;

/// One value for every line.
type PerLine = [f32; LINES];

/// One block of every line.
type Lines = [[f32; HALF_BLOCK]; LINES];

/// Lengths of the delay lines in frames at half rate. All are different primes, so that no two
/// repeats coincide, and at least one block, so that a block can be read before it is written.
const SPREAD: [usize; LINES] = [
    67, 97, 127, 151, 179, 211, 233, 263, 293, 317, 349, 379, 401, 433, 461, 491,
];
const SHORT: [usize; LINES] = [
    71, 173, 277, 373, 479, 577, 683, 787, 887, 991, 1091, 1193, 1291, 1399, 1499, 1601,
];
const LONG: [usize; LINES] = [
    907, 997, 1117, 1249, 1381, 1549, 1723, 1931, 2143, 2393, 2671, 2971, 3319, 3701, 4127, 4597,
];

/// Where the low and the high decay time take over from the middle one, in hertz.
const LOW_SPLIT: f32 = 200.0;
const HIGH_SPLIT: f32 = 2_000.0;

/// Full turns per second of the slow movement, one for each pair of lines. No two are alike, so the
/// movement never repeats, and all are far below the rates at which speech pulses.
const TURNS: [f64; LINES / 2] = [0.091, -0.107, 0.127, -0.149, 0.173, -0.199, 0.229, -0.263];

/// Signs with which the lines add up to each channel. Every row of the mix adds to both with the
/// same weight, and the two channels have nothing in common.
const LEFT: PerLine = [
    1.0, 1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0, 1.0,
];
const RIGHT: PerLine = [
    1.0, -1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, -1.0,
];

/// Settings of [`EffectSettings::Reverb`](super::EffectSettings::Reverb).
///
/// Each is the seconds in which one band falls by 60 dB, from 0.1 to 60. The bands blend into one
/// another, so a long decay comes out a little shorter next to a short one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReverbSettings {
    /// Below about 200 Hz.
    pub low_decay: f32,
    /// Between the two.
    pub decay: f32,
    /// Above about 2 kHz.
    pub high_decay: f32,
}

/// The effect. It takes about 220 KB, so it belongs on a shared bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reverb {
    rate: HalfRate,
    spread: DelayLines,
    short: DelayLines,
    long: DelayLines,
    damping: Damping,
    /// Angle of each pair of lines, as a share of a full turn.
    angles: [f64; LINES / 2],
    /// Makes long and short decays equally loud.
    gain: f32,
}

impl Reverb {
    pub(super) fn new(settings: ReverbSettings) -> Self {
        let damping = Damping::new(settings);
        let kept = damping.middle.iter().map(|gain| gain * gain).sum::<f32>() / LINES as f32;
        Self {
            rate: HalfRate::default(),
            spread: DelayLines::new(SPREAD),
            short: DelayLines::new(SHORT),
            long: DelayLines::new(LONG),
            damping,
            angles: std::array::from_fn(|pair| pair as f64 / LINES as f64),
            gain: (1.0 - kept).sqrt() / (LINES as f32).sqrt(),
        }
    }

    /// Turns the pairs of lines into each other, a little further with every frame.
    fn turn(&mut self, lines: &mut Lines) {
        let step = BLOCK as f64 / f64::from(SAMPLE_RATE);
        let (first, second) = lines.split_at_mut(LINES / 2);
        for (pair, (first, second)) in first.iter_mut().zip(second).enumerate() {
            let from = self.angles[pair];
            let to = from + TURNS[pair] * step;
            self.angles[pair] = to.fract();
            let ([sin, cos], [sin_end, cos_end]) = (sin_cos(from), sin_cos(to));
            for (i, (a, b)) in first.iter_mut().zip(second).enumerate() {
                // The straight line between two points of a circle stays inside it, so the
                // movement cannot add energy.
                let share = i as f32 / HALF_BLOCK as f32;
                let sin = sin + (sin_end - sin) * share;
                let cos = cos + (cos_end - cos) * share;
                (*a, *b) = (*a * cos - *b * sin, *a * sin + *b * cos);
            }
        }
    }
}

fn sin_cos(turns: f64) -> [f32; 2] {
    let (sin, cos) = (turns * TAU).sin_cos();
    [sin as f32, cos as f32]
}

impl Effect for Reverb {
    fn process(
        &mut self,
        _music: &Music,
        _sidechain: Option<&StereoBlock>,
        audio: &mut StereoBlock,
    ) {
        let input = self.rate.down(audio);
        let sound: Lines = std::array::from_fn(|l| input[l % 2]);
        let mut sound = self.spread.replace(&sound);
        mix(&mut sound);

        let mut returning = self.long.read();
        self.damping.process(&mut returning);
        mix(&mut returning);
        self.turn(&mut returning);
        let samples = sound.as_flattened_mut().iter_mut();
        for (sample, returning) in samples.zip(returning.as_flattened()) {
            *sample = flush(*sample + returning);
        }
        sound = self.short.replace(&sound);
        mix(&mut sound);
        self.long.write(&sound);

        let mut out: HalfBlock = [[0.0; HALF_BLOCK]; 2];
        for (out, signs) in out.iter_mut().zip([LEFT, RIGHT]) {
            for (line, sign) in sound.iter().zip(signs) {
                for (out, sample) in out.iter_mut().zip(line) {
                    *out += sample * sign * self.gain;
                }
            }
        }
        self.rate.up(&out, audio);
    }
}

/// Spreads every line evenly over all of them, without changing the total energy: a Hadamard
/// matrix.
fn mix(lines: &mut Lines) {
    let samples = lines.as_flattened_mut();
    let mut half = samples.len() / 2;
    while half >= HALF_BLOCK {
        for group in samples.chunks_exact_mut(2 * half) {
            let (first, second) = group.split_at_mut(half);
            for (a, b) in first.iter_mut().zip(second) {
                (*a, *b) = (*a + *b, *a - *b);
            }
        }
        half /= 2;
    }
    for sample in samples {
        *sample *= 0.25;
    }
}

/// Delays of different lengths, side by side.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DelayLines(Vec<FixedDelay>);

impl DelayLines {
    fn new(lengths: [usize; LINES]) -> Self {
        Self(lengths.into_iter().map(FixedDelay::new).collect())
    }

    /// The oldest block of every line.
    fn read(&self) -> Lines {
        let mut blocks = [[0.0; HALF_BLOCK]; LINES];
        for (line, block) in self.0.iter().zip(&mut blocks) {
            line.read(block);
        }
        blocks
    }

    /// Replaces the oldest block of every line.
    fn write(&mut self, blocks: &Lines) {
        for (line, block) in self.0.iter_mut().zip(blocks) {
            line.write(block);
        }
    }

    /// Writes a block and returns the one it replaces.
    fn replace(&mut self, blocks: &Lines) -> Lines {
        let oldest = self.read();
        self.write(blocks);
        oldest
    }
}

/// What the sound loses on every way around the loop.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Damping {
    middle: PerLine,
    /// Gains of the lows and highs relative to the middle.
    low: PerLine,
    high: PerLine,
    /// What lies below each split.
    below_low: PerLine,
    below_high: PerLine,
}

impl Damping {
    fn new(settings: ReverbSettings) -> Self {
        // The mix gives every sound an even share of the short lines, so their average is enough.
        let short = SHORT.iter().sum::<usize>() / LINES;
        let gains = |seconds: f32| {
            LONG.map(|long| {
                let pass = (short + long) as f32 / HALF_RATE as f32;
                0.001_f32.powf(pass / seconds)
            })
        };
        let middle = gains(settings.decay);
        let relative = |gains: PerLine| std::array::from_fn(|l| gains[l] / middle[l]);
        Self {
            middle,
            low: relative(gains(settings.low_decay)),
            high: relative(gains(settings.high_decay)),
            below_low: [0.0; LINES],
            below_high: [0.0; LINES],
        }
    }

    fn process(&mut self, lines: &mut Lines) {
        let step = |split: f32| 1.0 - (-TAU as f32 * split / HALF_RATE as f32).exp();
        let (low_step, high_step) = (step(LOW_SPLIT), step(HIGH_SPLIT));
        for i in 0..HALF_BLOCK {
            // Each sample depends on the one before it, so the lines are computed side by side.
            let mut frame: PerLine = std::array::from_fn(|l| lines[l][i]);
            for (l, sample) in frame.iter_mut().enumerate() {
                let below = &mut self.below_high[l];
                *below = flush(*below + (*sample - *below) * high_step);
                let darkened = *below + (*sample - *below) * self.high[l];

                let below = &mut self.below_low[l];
                *below = flush(*below + (darkened - *below) * low_step);
                *sample = (darkened + *below * (self.low[l] - 1.0)) * self.middle[l];
            }
            for (line, sample) in lines.iter_mut().zip(frame) {
                line[i] = sample;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        effects::EffectSettings,
        test_sound::{Recording, level_at, noise, run, sine, spectrum},
    };

    const LONG_DECAY: ReverbSettings = ReverbSettings {
        low_decay: 6.0,
        decay: 8.0,
        high_decay: 2.0,
    };

    /// What follows a single click in the left channel.
    fn click(settings: ReverbSettings, seconds: f64) -> Recording {
        let mut first = true;
        let sound = sine(0.0, seconds).map(|mut block| {
            if std::mem::take(&mut first) {
                block.left[0] = 1.0;
            }
            block
        });
        run(EffectSettings::Reverb(settings), sound)
    }

    /// The bins of a spectrum between two frequencies.
    fn band(spectrum: &[f64], from: f64, to: f64) -> &[f64] {
        let bin = |frequency: f64| {
            let share = frequency / f64::from(SAMPLE_RATE);
            (share * 2.0 * spectrum.len() as f64) as usize
        };
        &spectrum[bin(from)..bin(to)]
    }

    fn mean(values: &[f64]) -> f64 {
        values.iter().sum::<f64>() / values.len() as f64
    }

    #[test]
    fn each_band_decays_in_its_own_time() {
        let settings = ReverbSettings {
            low_decay: 2.0,
            decay: 4.0,
            high_decay: 1.0,
        };
        let heard = click(settings, 4.0);
        let window = 1 << 16;
        let [early, late] = [0.3, 2.3].map(|start| {
            let start = (start * f64::from(SAMPLE_RATE)) as usize;
            spectrum(&heard.left[start..][..window])
        });
        let decay = |from, to| {
            let drop = mean(band(&early, from, to)) / mean(band(&late, from, to));
            2.0 * 60.0 / (10.0 * drop.log10())
        };
        let decays = [(40.0, 80.0), (500.0, 800.0), (8_000.0, 10_000.0)].map(|(a, b)| decay(a, b));
        assert!((1.9..2.6).contains(&decays[0]), "{decays:?}");
        assert!((3.0..4.0).contains(&decays[1]), "{decays:?}");
        assert!((0.9..1.4).contains(&decays[2]), "{decays:?}");
    }

    /// How closely a short stretch resembles noise, by the share of samples beyond one standard
    /// deviation: about 1 for noise, near 0 for a few separate echoes (Abel and Huang, 2006).
    fn density(samples: &[f32]) -> f32 {
        let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
        let outside = samples.iter().filter(|s| **s * **s > power).count();
        outside as f32 / samples.len() as f32 / 0.3173
    }

    #[test]
    fn echoes_are_as_dense_as_noise_after_a_tenth_of_a_second() {
        let heard = click(LONG_DECAY, 1.0);
        for channel in [&heard.left, &heard.right] {
            let stretches = channel[4_800..].as_chunks::<1_920>().0.iter();
            let densities: Vec<_> = stretches.map(|stretch| density(stretch)).collect();
            let average = densities.iter().sum::<f32>() / densities.len() as f32;
            assert!(average > 0.85, "{densities:?}");
            assert!(densities.iter().all(|&d| d > 0.7), "{densities:?}");
        }
    }

    #[test]
    fn no_frequency_rings_on_above_the_rest() {
        let heard = click(LONG_DECAY, 10.0);
        let tail = spectrum(&heard.left[8 * SAMPLE_RATE as usize..][..1 << 16]);
        for step in 0..40 {
            let from = 200.0 * 2.0_f64.powf(f64::from(step) / 10.0);
            let band = band(&tail, from, from * 1.09);
            let loudest = band.iter().copied().fold(0.0, f64::max) / mean(band);
            // Noise stays below about 12. With the slow movement switched off, this exceeds 30.
            assert!(loudest < 20.0, "{loudest} above {from} Hz");
        }
    }

    #[test]
    fn a_held_note_moves_slowly_without_pulsing() {
        // Level of the note at 512 moments, 20 per second.
        let heard = run(EffectSettings::Reverb(LONG_DECAY), sine(440.0, 36.0));
        let moments = heard.left[480_000..].as_chunks::<2_400>().0.iter();
        let level = |moment: &[f32; 2_400]| 10.0_f64.powf(level_at(moment, 440.0) / 20.0);
        let levels: Vec<_> = moments.take(512).map(|m| level(m) as f32).collect();
        let movement = spectrum(&levels);
        let between = |from: f64, to: f64| {
            let bins = [from, to].map(|frequency| (frequency / 20.0 * 512.0) as usize);
            movement[bins[0]..bins[1]].iter().sum::<f64>()
        };
        let (slow, speech_like) = (between(0.1, 2.0), between(2.0, 8.0));
        assert!(slow > 0.001 * movement[0], "it hardly moves");
        assert!(speech_like < 0.02 * slow, "{}", speech_like / slow);
    }

    #[test]
    fn channels_share_little() {
        let heard = click(LONG_DECAY, 2.0);
        let product = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
        let (left, right) = (&heard.left[4_800..], &heard.right[4_800..]);
        let common = product(left, right) / (product(left, left) * product(right, right)).sqrt();
        assert!(common.abs() < 0.2, "{common}");
    }

    #[test]
    fn long_loud_input_never_builds_up() {
        for decay in [0.1, 8.0, 60.0] {
            let settings = ReverbSettings {
                low_decay: decay,
                decay,
                high_decay: decay,
            };
            let heard = run(EffectSettings::Reverb(settings), noise(1.0, 120.0));
            let level = |second: usize| {
                let samples = &heard.left[second * SAMPLE_RATE as usize..][..1 << 16];
                (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
            };
            // The input has a level of 0.58. Half of it lies above what the reverb keeps.
            assert!((0.2..0.8).contains(&level(118)), "{decay}: {}", level(118));
            assert!(level(118) < 1.2 * level(80), "{decay}");
            assert!(heard.peak() < 4.0, "{decay}");
        }
    }

    #[test]
    fn stays_within_its_share_of_a_snapshot() {
        let reverb = Reverb::new(LONG_DECAY);
        let bytes = postcard::to_allocvec(&reverb).expect("the reverb can be written");
        assert!(bytes.len() < 260_000, "{}", bytes.len());
    }
}
