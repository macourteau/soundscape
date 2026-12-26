use std::{
    array,
    f64::consts::{PI, TAU},
};

use crate::{
    audio::{Rate, SAMPLE_RATE},
    chance::mix,
    time::SampleTime,
};

/// Two independent samples of white noise, evenly distributed from -1 to 1.
///
/// They depend only on the source and the time in samples, so noise has no state and replays
/// exactly. Sounds should use different sources, because the same noise twice is only louder.
fn white(source: u8, time: u64) -> [f32; 2] {
    let bits = mix(u64::from(source) << 56 ^ time);
    [bits as i32, (bits >> 32) as i32].map(|half| half as f32 / 2_147_483_648.0)
}

/// Simple low-passes in a row, which fall by 6 dB per octave each.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LowPasses {
    pub(crate) stages: u8,
    /// Their corner in hertz.
    pub(crate) corner: f32,
}

/// Frequencies at which the color of noise is fitted.
const FITTED: usize = 4;

/// Samples that make up one of colored noise.
const TAPS: usize = 2 * FITTED - 1;

/// White noise from some moment on, for low-passes that fall as they do at the rate of the clock.
///
/// Its power per hertz is the same at every rate. But a digital low-pass falls less steeply towards
/// half the sample rate, so it does not sound the same at another one. The noise makes up for it:
/// what comes out of the low-passes is the same at every rate.
#[derive(Debug, Clone)]
pub(crate) struct WhiteNoise {
    source: u8,
    rate: Rate,
    /// The next sample, counted from the start of the timeline.
    time: u64,
    /// The last samples, newest first, and how much of each is heard. Unused at the rate of the
    /// clock.
    recent: [[f32; 2]; TAPS],
    shares: [f32; TAPS],
}

impl WhiteNoise {
    /// `filters` are those that the noise is to go through.
    pub(crate) fn new(source: u8, start: SampleTime, rate: Rate, filters: LowPasses) -> Self {
        let time = rate.sample(start);
        let mut noise = Self {
            source,
            rate,
            time,
            recent: [[0.0; 2]; TAPS],
            shares: [0.0; TAPS],
        };
        if !rate.is_clock() {
            noise.shares = shares(rate, filters);
            for (earlier, recent) in noise.recent.iter_mut().enumerate() {
                *recent = white(source, time.wrapping_sub(earlier as u64 + 1));
            }
        }
        noise
    }

    pub(crate) const fn rate(&self) -> Rate {
        self.rate
    }

    /// How strong the noise is at a frequency, next to noise at the rate of the clock.
    pub(crate) fn strength(&self, hertz: f64) -> f64 {
        if self.rate.is_clock() {
            return 1.0;
        }
        let angle = TAU * hertz / f64::from(self.rate.hertz());
        let heard = self.shares.iter().enumerate().map(|(index, &share)| {
            let away = index.abs_diff(FITTED - 1) as f64;
            f64::from(share) * (away * angle).cos()
        });
        heard.sum()
    }

    /// The next sample of both.
    pub(crate) fn draw(&mut self) -> [f32; 2] {
        let sample = white(self.source, self.time);
        self.time += 1;
        if self.rate.is_clock() {
            return sample;
        }
        self.recent.rotate_right(1);
        self.recent[0] = sample;
        [0, 1].map(|part| {
            let heard = self.recent.iter().zip(self.shares);
            heard.map(|(sample, share)| sample[part] * share).sum()
        })
    }
}

/// How much of the last samples is heard.
///
/// The same share of a sample before the middle one as of that after it adds a cosine to the
/// strength of the noise over its frequency. A few of them follow any smooth curve.
fn shares(rate: Rate, filters: LowPasses) -> [f32; TAPS] {
    /// Above this frequency, noise at a higher rate goes on as a zero for each low-pass has it. The
    /// clock has nothing to compare it with, and the exact curve would rise without end.
    const COMPARED: f64 = 15_000.0;
    let samples = f64::from(rate.hertz());
    let bend = |hertz: f64| 1.0 - (TAU * hertz / samples).cos();
    let lacks = |hertz| {
        let [clock, own] = [Rate::CLOCK, rate].map(|rate| passed(filters.corner, hertz, rate));
        clock / own
    };
    let wanted = |hertz| {
        let one = if samples < f64::from(SAMPLE_RATE) {
            lacks(hertz)
        } else {
            1.0 + (lacks(COMPARED) - 1.0) * bend(hertz) / bend(COMPARED)
        };
        (rate.per_tick() * one.powi(filters.stages.into())).sqrt()
    };
    let angles: [f64; FITTED] = array::from_fn(|place| PI * (place as f64 + 0.5) / FITTED as f64);
    let wanted = angles.map(|angle| wanted(angle / TAU * samples));
    array::from_fn(|index| {
        let away = index.abs_diff(FITTED - 1) as f64;
        let parts = angles.iter().zip(wanted);
        let sum: f64 = parts
            .map(|(angle, wanted)| wanted * (away * angle).cos())
            .sum();
        (sum / FITTED as f64) as f32
    })
}

/// Share of the power that a simple low-pass lets through.
fn passed(corner: f32, hertz: f64, rate: Rate) -> f64 {
    let samples = f64::from(rate.hertz());
    let keep = (-TAU * f64::from(corner) / samples).exp();
    let lost = (1.0 - keep).powi(2);
    lost / (lost + 4.0 * keep * (PI * hertz / samples).sin().powi(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_even_and_independent() {
        const COUNT: u64 = 100_000;
        let mean = |product: &dyn Fn(u64) -> f32| {
            let sum: f64 = (0..COUNT).map(|time| f64::from(product(time))).sum();
            sum / COUNT as f64
        };
        let first = |time| white(1, time)[0];
        assert!(mean(&first).abs() < 0.01);
        assert!((mean(&|time| first(time).powi(2)) - 1.0 / 3.0).abs() < 0.01);
        assert!(mean(&|time| first(time) * first(time + 1)).abs() < 0.01);
        assert!(mean(&|time| first(time) * white(1, time)[1]).abs() < 0.01);
        assert!(mean(&|time| first(time) * white(2, time)[0]).abs() < 0.01);
    }

    #[test]
    fn low_passes_let_the_same_noise_through_at_every_rate() {
        for hertz in [
            8_000, 11_111, 16_000, 32_000, 44_100, 48_001, 96_000, 192_000,
        ] {
            let rate = Rate::new(hertz).expect("a rate in the range");
            for (stages, corner) in [(2, 100.0), (4, 300.0), (4, 3_400.0)] {
                let noise = WhiteNoise::new(1, SampleTime(0), rate, LowPasses { stages, corner });
                // In steps of a sixth of an octave, almost up to half the rate.
                let steps = (0..).map(|step| 30.0 * (f64::from(step) / 6.0).exp2());
                for hertz in steps.take_while(|&at| at < f64::from(hertz).min(32_000.0) * 0.47) {
                    let filtered =
                        |rate| 10.0 * f64::from(stages) * passed(corner, hertz, rate).log10();
                    let density = 10.0 * rate.per_tick().log10();
                    let heard = 20.0 * noise.strength(hertz).log10() + filtered(rate) - density;
                    let wrong = heard - filtered(Rate::CLOCK);
                    assert!(
                        wrong.abs() < 0.3,
                        "{corner}, {hertz} Hz, {rate:?}: {wrong} dB"
                    );
                }
            }
        }
    }
}
