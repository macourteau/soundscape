use std::{array, f64::consts::TAU};

use serde::{Deserialize, Serialize};

use super::{Four, WhiteNoise, sum};
use crate::audio::{Rate, SAMPLE_RATE};

/// Bands of each side.
pub(crate) const BANDS: usize = 4;

/// The bands of the left side, then those of the right.
const LANES: usize = 2 * BANDS;

/// Four narrow band-pass filters for each side of a stereo sound.
///
/// Two resonators in a row make up each band. They can be as narrow as a fraction of a hertz, where
/// noise turns into tones that swell and fade, and their frequency can move while they ring. Eight
/// bands cost about as much as eight sines.
///
/// Noise through a band trembles at rates up to the width of the band, so for a steady sound use
/// widths far below 1 or far above 10 Hz.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Resonators {
    /// Gain at the last sample rendered.
    gain: [f32; LANES],
    first: Stage,
    second: Stage,
}

/// Points on shrinking circles, pushed along by their input.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Stage {
    cos: [f32; LANES],
    sin: [f32; LANES],
}

/// Where the bands of [`Resonators`] lie.
#[derive(Debug, Clone)]
pub(crate) struct Tuning {
    cos: [f32; LANES],
    sin: [f32; LANES],
    /// Share of the input that enters each stage.
    input: [f32; 2],
    rate: Rate,
    /// What a sample of the input adds to a circle besides itself, unless the rate is that of the
    /// clock.
    turn: [[f32; LANES]; 2],
}

impl Tuning {
    /// Bands at these frequencies, each about `width` hertz wide. The noise keeps the power that it
    /// has at the rate of the clock.
    pub(crate) fn new(hertz: [f64; BANDS], width: f32, noise: &WhiteNoise) -> Self {
        let rate = noise.rate();
        let samples = f64::from(rate.hertz());
        let keep = (-TAU / 2.0 * f64::from(width) / samples).exp();
        let turns = hertz.map(|hertz| (TAU * hertz / samples).sin_cos());
        let lost = 1.0 - keep * keep;
        let left = (1.0 + keep * keep) / (8.0 * lost.powi(3)) * (1.0 - keep).powi(4);
        // The ringing of a band starts with a whole sample. That adds lows, and more of them at a
        // lower rate, because a sample lasts longer there. A start in another phase makes up for it.
        // Its strength, which is taken from both stages, makes up for that of the noise.
        let turn = hertz.map(|hertz| {
            let strength = noise.strength(hertz).sqrt().recip();
            let ahead = TAU / 2.0 * hertz * (1.0 / samples - 1.0 / f64::from(SAMPLE_RATE));
            let (sin, cos) = ahead.sin_cos();
            [(strength * cos - 1.0) as f32, (strength * sin) as f32]
        });
        Self {
            cos: array::from_fn(|lane| (turns[lane % BANDS].1 * keep) as f32),
            sin: array::from_fn(|lane| (turns[lane % BANDS].0 * keep) as f32),
            input: [(1.0 - keep) / left.sqrt(), 1.0 - keep].map(|share| share as f32),
            rate,
            turn: [0, 1].map(|part| array::from_fn(|lane| turn[lane % BANDS][part])),
        }
    }
}

/// The bands of the left and of the right side.
type Sides = [Four; 2];

/// Puts lanes into vectors.
fn sides(lanes: [f32; LANES]) -> Sides {
    [0, 1].map(|side| Four::from(array::from_fn(|band| lanes[side * BANDS + band])))
}

/// Takes them out again.
fn lanes(sides: Sides) -> [f32; LANES] {
    let sides = sides.map(Four::lanes);
    array::from_fn(|lane| sides[lane / BANDS][lane % BANDS])
}

/// A [`Stage`] while it runs, with what its [`Tuning`] says about it. The compiler does not find the
/// vector instructions by itself.
struct Running {
    cos: Sides,
    sin: Sides,
    turn_cos: Sides,
    turn_sin: Sides,
    share: Four,
    /// As in [`Tuning`], if the rate is not that of the clock.
    turn: Option<[Sides; 2]>,
}

impl Running {
    #[inline]
    fn new(stage: &Stage, tuning: &Tuning, share: f32) -> Self {
        Self {
            cos: sides(stage.cos),
            sin: sides(stage.sin),
            turn_cos: sides(tuning.cos),
            turn_sin: sides(tuning.sin),
            share: Four::splat(share),
            turn: (!tuning.rate.is_clock()).then(|| tuning.turn.map(sides)),
        }
    }

    /// The next sample of all bands.
    ///
    /// Natively the compiler would call it for every sample, which makes the whole engine 5% slower.
    #[allow(clippy::inline_always, reason = "see above")]
    #[inline(always)]
    fn step(&mut self, input: Sides) -> Sides {
        for side in 0..2 {
            let (cos, sin) = (self.cos[side], self.sin[side]);
            let (turn_cos, turn_sin) = (self.turn_cos[side], self.turn_sin[side]);
            let input = input[side] * self.share;
            self.cos[side] = cos * turn_cos - sin * turn_sin + input;
            self.sin[side] = sin * turn_cos + cos * turn_sin;
            if let Some([cos, sin]) = &self.turn {
                self.cos[side] = self.cos[side] + input * cos[side];
                self.sin[side] = self.sin[side] + input * sin[side];
            }
        }
        self.cos
    }

    fn stage(self) -> Stage {
        Stage {
            cos: lanes(self.cos),
            sin: lanes(self.sin),
        }
    }
}

impl Resonators {
    /// Adds the bands of a stereo input to the output. During the stretch the gains, those of the
    /// left bands and those of the right ones, move in a straight line to new values.
    pub(crate) fn render(
        &mut self,
        input: &[[f32; 2]],
        tuning: &Tuning,
        gains: [[f32; BANDS]; 2],
        [left, right]: [&mut [f32]; 2],
    ) {
        let goal: [f32; LANES] = array::from_fn(|lane| gains[lane / BANDS][lane % BANDS]);
        let step = sides(array::from_fn(|lane| {
            (goal[lane] - self.gain[lane]) / input.len() as f32
        }));
        let mut gain = sides(self.gain);
        let mut first = Running::new(&self.first, tuning, tuning.input[0]);
        let mut second = Running::new(&self.second, tuning, tuning.input[1]);
        for ((input, left), right) in input.iter().zip(left).zip(right) {
            let ringing = second.step(first.step(input.map(Four::splat)));
            gain = [0, 1].map(|side| gain[side] + step[side]);
            let [on_left, on_right] = [0, 1].map(|side| ringing[side] * gain[side]);
            *left += sum(on_left.lanes());
            *right += sum(on_right.lanes());
        }
        self.gain = goal;
        (self.first, self.second) = (first.stage(), second.stage());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dsp::LowPasses, time::SampleTime};

    /// Noise for bands around some frequency.
    fn noise(rate: Rate) -> WhiteNoise {
        let skirts = LowPasses {
            stages: 2,
            corner: 70.0,
        };
        WhiteNoise::new(9, SampleTime(0), rate, skirts)
    }

    /// Mean square of what one band makes of an input.
    fn power(
        rate: Rate,
        hertz: f64,
        width: f32,
        seconds: u64,
        mut input: impl FnMut(u64) -> f32,
    ) -> f64 {
        let mut resonators = Resonators::default();
        let tuning = Tuning::new([hertz, 1.0, 1.0, 1.0], width, &noise(rate));
        let count = seconds * u64::from(rate.hertz());
        let mut sum = 0.0;
        for time in 0..count {
            let (mut left, mut right) = ([0.0], [0.0]);
            let input = [[input(time), 0.0]];
            resonators.render(
                &input,
                &tuning,
                [[1.0, 0.0, 0.0, 0.0]; 2],
                [&mut left, &mut right],
            );
            assert!(right[0].abs() <= 0.0, "the sides are separate");
            sum += f64::from(left[0]).powi(2);
        }
        sum / count as f64
    }

    fn sine(rate: Rate, hertz: f64) -> impl Fn(u64) -> f32 {
        move |time| (TAU * hertz * time as f64 / f64::from(rate.hertz())).sin() as f32
    }

    #[test]
    fn white_noise_keeps_its_power_at_any_width() {
        for width in [20.0, 200.0] {
            let mut noise = noise(Rate::CLOCK);
            let power = power(Rate::CLOCK, 1000.0, width, 10, |_| noise.draw()[0]) * 3.0;
            assert!((0.8..1.25).contains(&power), "{width}: {power}");
        }
    }

    #[test]
    fn shapes_noise_equally_at_every_rate() {
        // Below, above and in the middle of a band.
        for (hertz, band) in [(50.0, 500.0), (700.0, 500.0), (2500.0, 2500.0)] {
            let heard = |rate: Rate| {
                let noise = noise(rate).strength(hertz).powi(2) / rate.per_tick();
                10.0 * (power(rate, band, 70.0, 1, sine(rate, hertz)) * noise).log10()
            };
            let usual = heard(Rate::CLOCK);
            for rate in [8_000, 192_000].map(Rate::new) {
                let heard = heard(rate.expect("a rate in the range"));
                let case = format!("{hertz} Hz in {band} at {rate:?}: {heard} {usual}");
                assert!((heard - usual).abs() < 0.2, "{case}");
            }
        }
    }

    #[test]
    fn passes_only_its_band() {
        let power = |hertz| power(Rate::CLOCK, 1000.0, 20.0, 1, sine(Rate::CLOCK, hertz));
        let inside = power(1000.0);
        let edge = power(1006.4) / inside;
        assert!((0.4..0.6).contains(&edge), "{edge}");
        assert!(power(1200.0) / inside < 1e-4);
    }
    /// What [`Resonators::render`] adds for one band, one number at a time.
    fn alone(
        input: &[[f32; 2]],
        tuning: &Tuning,
        [from, to]: [f32; 2],
        lane: usize,
    ) -> impl Iterator<Item = f32> {
        let mut stages = [[0.0_f32; 2]; 2];
        let step = (to - from) / input.len() as f32;
        let mut gain = from;
        input.iter().map(move |input| {
            let mut sound = input[lane / BANDS];
            for (stage, share) in stages.iter_mut().zip(tuning.input) {
                let [cos, sin] = *stage;
                let input = sound * share;
                stage[0] = cos * tuning.cos[lane] - sin * tuning.sin[lane] + input;
                stage[1] = sin * tuning.cos[lane] + cos * tuning.sin[lane];
                if !tuning.rate.is_clock() {
                    stage[0] += input * tuning.turn[0][lane];
                    stage[1] += input * tuning.turn[1][lane];
                }
                sound = stage[0];
            }
            gain += step;
            sound * gain
        })
    }

    #[test]
    fn computes_side_by_side_what_each_band_gives_alone() {
        for rate in [48_000, 44_100, 8_000].map(|hertz| Rate::new(hertz).expect("in the range")) {
            let mut noise = noise(rate);
            let input: Vec<_> = (0..501).map(|_| noise.draw()).collect();
            let tuning = Tuning::new([300.0, 710.0, 1_300.0, 2_900.0], 40.0, &noise);
            let gains = [[0.1, 0.9, 0.4, 0.7], [0.8, 0.2, 0.6, 0.3]];
            let mut sides = [(); 2].map(|()| vec![0.0; input.len()]);
            let [left, right] = &mut sides;
            Resonators::default().render(&input, &tuning, gains, [left, right]);
            for (side, heard) in sides.iter().enumerate() {
                let mut bands: [_; BANDS] = array::from_fn(|band| {
                    alone(
                        &input,
                        &tuning,
                        [0.0, gains[side][band]],
                        side * BANDS + band,
                    )
                });
                for (time, heard) in heard.iter().enumerate() {
                    let bands = bands.each_mut().map(|band| band.next().expect("as many"));
                    let expected = sum(bands);
                    assert_eq!(
                        heard.to_bits(),
                        expected.to_bits(),
                        "{side} {time} {rate:?}"
                    );
                }
            }
        }
    }
}
