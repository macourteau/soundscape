//! Conversion between the rate of the sound and that of the clock.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::{
    audio::{MOST, Rate, SAMPLE_RATE, StereoBlock},
    time::SampleTime,
};

/// Half the length of the low-pass, in samples at the lower of the two rates.
const HALF: usize = 16;

/// Places between two samples for which the weights are computed. Those in between are mixed from
/// the two nearest.
const PLACES: usize = 256;

/// Shape of the Kaiser window: 80 dB.
const BETA: f64 = 7.86;

/// Weights that are added up side by side.
const LANES: usize = 8;

/// A low-pass that is evaluated wherever the other rate has a sample. It is flat up to 0.42
/// times the lower rate.
///
/// It counts in whole numbers, so any two rates stay in step for good.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Resampler {
    from: Rate,
    to: Rate,
    /// The samples of each channel that are still needed.
    earlier: [Vec<f32>; 2],
    /// For each of the [`PLACES`], how much each sample around it counts. Computed again if
    /// it is missing.
    #[serde(skip)]
    weights: Vec<f32>,
}

impl Resampler {
    /// A converter that has heard silence.
    pub(crate) fn new(from: Rate, to: Rate) -> Self {
        let mut resampler = Self {
            from,
            to,
            earlier: Default::default(),
            weights: Vec::new(),
        };
        // A block of the output can start half a sample of the input before that of the input.
        let [from, to] = [from, to].map(|rate| u64::from(rate.hertz()));
        let late = (resampler.late() + from / 2).div_ceil(to) as usize;
        let earlier = late + resampler.taps() / 2;
        resampler.earlier = [(); 2].map(|()| vec![0.0; earlier]);
        resampler
    }

    /// How late sound is after a conversion between a rate and that of the clock, in samples at the
    /// former: just enough to hear the later half of the low-pass, however its length and the start
    /// of a block are rounded.
    pub(crate) fn latency(rate: Rate) -> usize {
        ((HALF + 4) as f64 * rate.per_tick().max(1.0)).ceil() as usize
    }

    /// The same for this conversion. The unit is such that one sample of the input has as many as
    /// there are samples per second in the output.
    fn late(&self) -> u64 {
        let other = if self.from.is_clock() {
            self.to
        } else {
            self.from
        };
        Self::latency(other) as u64 * u64::from(SAMPLE_RATE)
    }

    /// Samples of the input for each at the lower rate.
    fn stretch(&self) -> f64 {
        (f64::from(self.from.hertz()) / f64::from(self.to.hertz())).max(1.0)
    }

    /// Length of the low-pass in samples of the input.
    fn taps(&self) -> usize {
        let half = (HALF as f64 * self.stretch()).ceil() as usize;
        (2 * half).next_multiple_of(LANES)
    }

    /// Converts the block that starts at some moment.
    pub(crate) fn process(
        &mut self,
        start: SampleTime,
        input: &StereoBlock,
        output: &mut StereoBlock,
    ) {
        let taps = self.taps();
        if self.weights.is_empty() {
            self.weights = weights(taps, self.stretch());
        }
        output.silence(self.to.block(start));
        let [from, to] = [self.from, self.to].map(|rate| u64::from(rate.hertz()));
        // Where the output is and where the input is, both in the unit of `late`.
        let first = self.to.sample(start) * from;
        let begin = self.from.sample(start) * to;
        let late = self.late();
        let channels = [
            (&input.left, &mut output.left),
            (&input.right, &mut output.right),
        ];
        for (earlier, (input, output)) in self.earlier.iter_mut().zip(channels) {
            let kept = earlier.len();
            earlier.reserve(MOST);
            earlier.extend_from_slice(input);
            // The low-pass reaches half its length back.
            let before = (kept + 1 - taps / 2) as u64 * to;
            for (index, output) in output.iter_mut().enumerate() {
                let place = first + index as u64 * from + before - begin - late;
                let row = (place % to) as f32 / to as f32 * PLACES as f32;
                let samples = &earlier[(place / to) as usize..][..taps];
                let rows = &self.weights[row as usize * taps..][..2 * taps];
                *output = weigh(samples, rows.split_at(taps), row.fract());
            }
            earlier.drain(..input.len());
        }
    }
}

/// The weights of the samples around each of the [`PLACES`], of which the last is on the next
/// sample.
fn weights(taps: usize, stretch: f64) -> Vec<f32> {
    let mut weights = Vec::with_capacity((PLACES + 1) * taps);
    for place in 0..=PLACES {
        let row = (0..taps).map(|tap| {
            let ahead = place as f64 / PLACES as f64;
            let distance = (tap as f64 - (taps / 2 - 1) as f64 - ahead) / stretch;
            let open = 1.0 - (distance / HALF as f64).powi(2);
            if open <= 0.0 {
                return 0.0;
            }
            let angle = PI * distance;
            let sinc = if angle == 0.0 {
                1.0
            } else {
                angle.sin() / angle
            };
            sinc * bessel(BETA * open.sqrt())
        });
        let row: Vec<_> = row.collect();
        let sum: f64 = row.iter().sum();
        weights.extend(row.iter().map(|weight| (weight / sum) as f32));
    }
    weights
}

/// The sum of the samples, weighted by a mix of two rows.
fn weigh(samples: &[f32], (near, next): (&[f32], &[f32]), share: f32) -> f32 {
    let [samples, near, next] = [samples, near, next].map(|all| all.as_chunks::<LANES>().0);
    let mut sums = [0.0; LANES];
    for (samples, (near, next)) in samples.iter().zip(near.iter().zip(next)) {
        for (lane, sum) in sums.iter_mut().enumerate() {
            let weight = near[lane] + (next[lane] - near[lane]) * share;
            *sum += samples[lane] * weight;
        }
    }
    sums.iter().sum()
}

/// The modified Bessel function of the first kind and order zero, which shapes a Kaiser window.
fn bessel(x: f64) -> f64 {
    let terms = (1..40).scan(1.0, |term, index| {
        *term *= (x / 2.0 / f64::from(index)).powi(2);
        Some(*term)
    });
    1.0 + terms.sum::<f64>()
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::audio::BLOCK;

    const RATES: [u32; 5] = [8_000, 11_111, 44_100, 47_999, 192_000];

    /// Converts a tone of half a second to other rates, one after the other.
    fn convert(hertz: f64, rates: &[Rate]) -> Vec<f32> {
        let mut path: Vec<_> = rates
            .windows(2)
            .map(|r| Resampler::new(r[0], r[1]))
            .collect();
        let mut heard = Vec::new();
        for start in (0..u64::from(SAMPLE_RATE) / 2)
            .step_by(BLOCK)
            .map(SampleTime)
        {
            let mut block = StereoBlock::SILENCE;
            block.silence(rates[0].block(start));
            for (index, sample) in (rates[0].sample(start)..).zip(&mut *block.left) {
                *sample = (TAU * hertz * index as f64 / f64::from(rates[0].hertz())).sin() as f32;
            }
            for step in &mut path {
                let mut output = StereoBlock::SILENCE;
                step.process(start, &block, &mut output);
                block = output;
            }
            heard.extend(&block.left);
        }
        heard
    }

    #[test]
    fn sound_that_goes_there_and_back_is_only_late() {
        for rate in RATES.map(|hertz| Rate::new(hertz).expect("a rate in the range")) {
            for share in [0.01, 0.35] {
                let hertz = share * f64::from(rate.hertz().min(SAMPLE_RATE));
                let sent = convert(hertz, &[rate]);
                let heard = convert(hertz, &[rate, Rate::CLOCK, rate]);
                let late = 2 * Resampler::latency(rate);
                // Once the low-passes have filled up.
                let pairs = sent.iter().zip(&heard[late..]).skip(2 * late);
                let error = pairs.fold(0.0, |most, (a, b)| (a - b).abs().max(most));
                assert!(error < 0.001, "{rate:?}, {hertz} Hz: {error}");
            }
        }
    }

    #[test]
    fn any_rate_has_the_samples_it_needs() {
        for hertz in (Rate::LOWEST..=Rate::HIGHEST).step_by(997) {
            let rate = Rate::new(hertz).expect("a rate in the range");
            // It panics if one is missing.
            convert(100.0, &[rate, Rate::CLOCK, rate]);
        }
    }

    #[test]
    fn nothing_folds_back() {
        let folded = |rates: [Rate; 2]| {
            let hertz = 0.62 * f64::from(rates[1].hertz());
            let heard = convert(hertz, &rates);
            let settled = &heard[heard.len() / 2..];
            settled
                .iter()
                .fold(0.0, |peak: f32, sample| peak.max(sample.abs()))
        };
        let [low, high] = [8_000, 192_000].map(|hertz| Rate::new(hertz).expect("in the range"));
        for rates in [[Rate::CLOCK, low], [high, Rate::CLOCK]] {
            assert!(folded(rates) < 0.0002, "{rates:?}: {}", folded(rates));
        }
    }
}
