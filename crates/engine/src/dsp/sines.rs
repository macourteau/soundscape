use std::{array, f64::consts::TAU};

use serde::{Deserialize, Serialize};

use super::sum;
use crate::audio::Rate;

/// Sines computed side by side.
pub(crate) const LANES: usize = 8;

/// Gains below this are not computed. It is 120 dB below full scale.
const INAUDIBLE: f32 = 1e-6;

/// Eight pairs of sines with a gain for each sine. The first ones of all pairs are heard together,
/// and so are the second ones.
///
/// They run as points on a circle, which need no trigonometry to move on. Their pitch is exact for
/// hours. Eight pairs cost about 0.25 ms per second of sound in WebAssembly.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct SinePairs {
    /// Gain at the last sample rendered.
    gains: [[f32; LANES]; 2],
    rows: [Sines; 2],
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Sines {
    cos: [f64; LANES],
    sin: [f64; LANES],
    /// The turn made with each sample at the frequency they are tuned to.
    turn_cos: [f64; LANES],
    turn_sin: [f64; LANES],
}

impl SinePairs {
    /// Sets the frequencies of one pair. It goes on from its present position.
    pub(crate) fn tune(&mut self, lane: usize, hertz: [f64; 2], rate: Rate) {
        for (sines, hertz) in self.rows.iter_mut().zip(hertz) {
            let (sin, cos) = (TAU * hertz / f64::from(rate.hertz())).sin_cos();
            sines.turn_cos[lane] = cos;
            sines.turn_sin[lane] = sin;
        }
    }

    /// Sets the positions of one pair in its cycle, from 0 to 1. A pair that was never placed is
    /// silent.
    pub(crate) fn place(&mut self, lane: usize, phases: [f64; 2]) {
        for (sines, phase) in self.rows.iter_mut().zip(phases) {
            (sines.sin[lane], sines.cos[lane]) = (TAU * phase).sin_cos();
        }
    }

    /// Adds the next samples of the first and of the second sines to `out`, two stretches of the same
    /// length. Meanwhile the gains move in a straight line to new values, and every sine is `shift`
    /// hertz above the frequency it is tuned to.
    pub(crate) fn render(
        &mut self,
        gains: [[f32; LANES]; 2],
        shift: f64,
        rate: Rate,
        out: [&mut [f32]; 2],
    ) {
        let samples = out[0].len();
        let from = std::mem::replace(&mut self.gains, gains);
        let (sin, cos) = (TAU * shift / f64::from(rate.hertz())).sin_cos();
        let further = ([cos; LANES], [sin; LANES]);
        let turns = self
            .rows
            .each_ref()
            .map(|sines| multiply((sines.turn_cos, sines.turn_sin), further));
        let mut every = from.iter().chain(&gains).flatten();
        if every.any(|&gain| gain > INAUDIBLE) {
            let steps = array::from_fn(|row| {
                array::from_fn(|lane| (gains[row][lane] - from[row][lane]) / samples as f32)
            });
            let points = array::from_fn(|row| Points::new(&self.rows[row], &turns[row]));
            Points::add(&points, from, steps, out);
        }
        for (sines, turn) in self.rows.iter_mut().zip(turns) {
            sines.skip(samples, turn);
        }
    }
}

impl Sines {
    /// Moves on by some samples: multiplies by that power of the turn made with each.
    fn skip(&mut self, samples: usize, mut turn: Turns) {
        let mut left = samples;
        while left > 0 {
            if left & 1 == 1 {
                (self.cos, self.sin) = multiply((self.cos, self.sin), turn);
            }
            turn = multiply(turn, turn);
            left >>= 1;
        }
    }
}

/// The points of [`Sines`] while a stretch of samples is computed.
///
/// Single precision is enough here because each stretch starts from the exact position.
#[derive(Clone)]
struct Points {
    cos: [f32; LANES],
    sin: [f32; LANES],
    turn_cos: [f32; LANES],
    turn_sin: [f32; LANES],
}

impl Points {
    fn new(sines: &Sines, turn: &Turns) -> Self {
        let single = |values: [f64; LANES]| values.map(|value| value as f32);
        Self {
            cos: single(sines.cos),
            sin: single(sines.sin),
            turn_cos: single(turn.0),
            turn_sin: single(turn.1),
        }
    }

    /// Adds both rows of sines, with gains that start at `gains` and change by `steps`.
    ///
    /// Whether the compiler finds the vector instructions here, which double the speed, depends on
    /// what is inlined and on taking the rows one by one. Measure any change.
    #[inline(never)]
    fn add(
        [first, second]: &[Self; 2],
        [mut first_gain, mut second_gain]: [[f32; LANES]; 2],
        [first_step, second_step]: [[f32; LANES]; 2],
        [first_out, second_out]: [&mut [f32]; 2],
    ) {
        let (mut first, mut second) = (first.clone(), second.clone());
        for (first_out, second_out) in first_out.iter_mut().zip(second_out) {
            *first_out += first.next(&mut first_gain, &first_step);
            *second_out += second.next(&mut second_gain, &second_step);
        }
    }

    /// The next sample of all sines together.
    #[allow(clippy::inline_always, reason = "see `add`")]
    #[inline(always)]
    fn next(&mut self, gain: &mut [f32; LANES], step: &[f32; LANES]) -> f32 {
        let mut heard = [0.0; LANES];
        for lane in 0..LANES {
            gain[lane] += step[lane];
            let (cos, sin) = (self.cos[lane], self.sin[lane]);
            heard[lane] = sin * gain[lane];
            self.cos[lane] = cos * self.turn_cos[lane] - sin * self.turn_sin[lane];
            self.sin[lane] = sin * self.turn_cos[lane] + cos * self.turn_sin[lane];
        }
        sum(array::from_fn(|lane| heard[lane] + heard[lane + LANES / 2]))
    }
}

/// Points or turns in rows of cosines and sines.
type Turns = ([f64; LANES], [f64; LANES]);

/// Turns one by the other.
fn multiply(a: Turns, b: Turns) -> Turns {
    (
        array::from_fn(|lane| a.0[lane] * b.0[lane] - a.1[lane] * b.1[lane]),
        array::from_fn(|lane| a.1[lane] * b.0[lane] + a.0[lane] * b.1[lane]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::SAMPLE_RATE;

    #[test]
    fn follows_the_exact_sine_however_time_is_divided_and_pitch_shifted() {
        const HERTZ: [f64; 2] = [440.3, 7001.7];
        const GAIN: [f64; 2] = [0.5, 0.25];
        let mut pairs = SinePairs::default();
        pairs.tune(5, HERTZ, Rate::CLOCK);
        let mut cycles = [0.25, 0.0];
        pairs.place(5, cycles);
        let gains =
            GAIN.map(|gain| array::from_fn(|lane| if lane == 5 { gain as f32 } else { 0.0 }));
        let mut time = 0;
        let stretches = [100, 1, 128, 37, 90].into_iter().cycle();
        let shifts = [0.0, 0.3, -0.35].into_iter().cycle();
        for (stretch, shift) in stretches.zip(shifts).take(4000) {
            let mut rows = [[0.0; 128]; 2];
            pairs.render(
                gains,
                shift,
                Rate::CLOCK,
                rows.each_mut().map(|row| &mut row[..stretch]),
            );
            for (((row, hertz), gain), cycles) in rows.iter().zip(HERTZ).zip(GAIN).zip(&mut cycles)
            {
                for (index, &sample) in row[..stretch].iter().enumerate() {
                    // The gains arrive at their value during the first stretch.
                    let arrived = (f64::from(time + index as u32 + 1) / 100.0).min(1.0);
                    let exact = arrived * gain * (TAU * *cycles).sin();
                    assert!(
                        (f64::from(sample) - exact).abs() < 1e-5,
                        "{hertz} at {time}"
                    );
                    *cycles = (*cycles + (hertz + shift) / f64::from(SAMPLE_RATE)).fract();
                }
            }
            time += stretch as u32;
        }
    }
}
