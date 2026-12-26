use std::{array, f64::consts::TAU};

use serde::{Deserialize, Serialize};

use super::{sine, sum};
use crate::audio::Rate;

/// Sines computed side by side.
pub(crate) const LANES: usize = 8;

/// Gains below this are not computed. It is 120 dB below full scale.
const INAUDIBLE: f32 = 1e-6;

/// Eight sines, each with [`COMPANIONS`] that are within about a hertz of it.
///
/// They run as points on a circle, which need no trigonometry to move on. Their pitch is exact for
/// hours. A companion is not computed as a sine of its own: seen from the main one, it is a tone of
/// the same pitch whose place in the cycle moves slowly. All of them together are therefore the
/// main sine and the one a quarter of a cycle ahead of it, at gains that change from stretch to
/// stretch, and any number of companions costs about as much as one. Eight sines cost about 0.25 ms
/// per second of sound in WebAssembly.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct SineStacks {
    /// Gains at the last sample rendered: in the centre, of the main sines and of those a quarter
    /// of a cycle ahead, and the same for the sides.
    gains: [[f32; LANES]; 4],
    main: Sines,
    companions: [Companions; COMPANIONS],
}

/// How many companions a sine has.
pub(crate) const COMPANIONS: usize = 2;

/// One companion of each sine.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Companions {
    /// How far they are above the main ones.
    hertz: [f32; LANES],
    /// How far they are ahead of them, in cycles.
    ahead: [f32; LANES],
}

/// How loud the sines of some [`SineStacks`] are.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Levels {
    /// The main ones, which are heard in the centre.
    pub(crate) main: [f32; LANES],
    /// What each companion adds to the centre and to the sides.
    pub(crate) companions: [[[f32; LANES]; 2]; COMPANIONS],
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Sines {
    cos: [f64; LANES],
    sin: [f64; LANES],
    /// The turn made with each sample at the frequency they are tuned to.
    turn_cos: [f64; LANES],
    turn_sin: [f64; LANES],
}

impl SineStacks {
    /// Sets the frequency of one sine and how many hertz its companions are above it. They go on
    /// from their present position.
    pub(crate) fn tune(&mut self, lane: usize, hertz: f64, apart: [f32; COMPANIONS], rate: Rate) {
        let (sin, cos) = (TAU * hertz / f64::from(rate.hertz())).sin_cos();
        self.main.turn_cos[lane] = cos;
        self.main.turn_sin[lane] = sin;
        for (companions, hertz) in self.companions.iter_mut().zip(apart) {
            companions.hertz[lane] = hertz;
        }
    }

    /// Sets the position of one sine in its cycle, and that of its companions, from 0 to 1. One
    /// that was never placed is silent.
    pub(crate) fn place(&mut self, lane: usize, phase: f64, companions: [f64; COMPANIONS]) {
        (self.main.sin[lane], self.main.cos[lane]) = (TAU * phase).sin_cos();
        for (row, companion) in self.companions.iter_mut().zip(companions) {
            row.ahead[lane] = (companion - phase).rem_euclid(1.0) as f32;
        }
    }

    /// Takes the positions of others and of their companions, so that both are in step.
    pub(crate) fn join(&mut self, other: &Self) {
        (self.main.cos, self.main.sin) = (other.main.cos, other.main.sin);
        for (companions, other) in self.companions.iter_mut().zip(&other.companions) {
            companions.ahead = other.ahead;
        }
    }

    /// Adds the next samples, which last for some `seconds`, to the centre and the sides in `out`,
    /// two stretches of the same length. Meanwhile the levels move in a straight line to new
    /// values.
    pub(crate) fn render(&mut self, levels: &Levels, seconds: f32, out: [&mut [f32]; 2]) {
        let samples = out[0].len();
        let mut gains = [levels.main, [0.0; LANES], [0.0; LANES], [0.0; LANES]];
        for (companions, levels) in self.companions.iter_mut().zip(&levels.companions) {
            companions.advance(seconds);
            if levels.iter().flatten().any(|level| level.abs() > INAUDIBLE) {
                companions.add_to(&mut gains, levels);
            }
        }
        let from = std::mem::replace(&mut self.gains, gains);
        let turn = (self.main.turn_cos, self.main.turn_sin);
        let mut every = from.iter().chain(&gains).flatten();
        if every.any(|&gain| gain.abs() > INAUDIBLE) {
            let steps = array::from_fn(|row| {
                array::from_fn(|lane| (gains[row][lane] - from[row][lane]) / samples as f32)
            });
            Points::new(&self.main, &turn).add(from, steps, out);
        }
        self.main.skip(samples, turn);
    }
}

impl Companions {
    fn advance(&mut self, seconds: f32) {
        for (ahead, hertz) in self.ahead.iter_mut().zip(&self.hertz) {
            *ahead += hertz * seconds;
            *ahead -= ahead.floor();
        }
    }

    /// Adds them, at their levels in the centre and on the sides, to the gains of the main sines
    /// and of those a quarter of a cycle ahead.
    fn add_to(&self, gains: &mut [[f32; LANES]; 4], levels: &[[f32; LANES]; 2]) {
        let sin = self.ahead.map(sine);
        let cos = self.ahead.map(|ahead| {
            let quarter = ahead + 0.25;
            sine(if quarter < 1.0 {
                quarter
            } else {
                quarter - 1.0
            })
        });
        for (row, levels) in levels.iter().enumerate() {
            for lane in 0..LANES {
                gains[2 * row][lane] += levels[lane] * cos[lane];
                gains[2 * row + 1][lane] += levels[lane] * sin[lane];
            }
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

    /// Adds the sines and those a quarter of a cycle ahead to the centre and to the sides, with
    /// gains that start at `gains` and change by `steps`.
    ///
    /// Whether the compiler finds the vector instructions here, which double the speed, depends on
    /// what is inlined. Measure any change.
    #[inline(never)]
    fn add(
        mut self,
        gains: [[f32; LANES]; 4],
        steps: [[f32; LANES]; 4],
        [centre, sides]: [&mut [f32]; 2],
    ) {
        let [mut sin_centre, mut cos_centre, mut sin_side, mut cos_side] = gains;
        for (centre, sides) in centre.iter_mut().zip(sides) {
            let mut middle = [0.0; LANES];
            let mut apart = [0.0; LANES];
            for lane in 0..LANES {
                let (cos, sin) = (self.cos[lane], self.sin[lane]);
                sin_centre[lane] += steps[0][lane];
                cos_centre[lane] += steps[1][lane];
                sin_side[lane] += steps[2][lane];
                cos_side[lane] += steps[3][lane];
                middle[lane] = sin * sin_centre[lane] + cos * cos_centre[lane];
                apart[lane] = sin * sin_side[lane] + cos * cos_side[lane];
                self.cos[lane] = cos * self.turn_cos[lane] - sin * self.turn_sin[lane];
                self.sin[lane] = sin * self.turn_cos[lane] + cos * self.turn_sin[lane];
            }
            *centre += sum(array::from_fn(|lane| {
                middle[lane] + middle[lane + LANES / 2]
            }));
            *sides += sum(array::from_fn(|lane| apart[lane] + apart[lane + LANES / 2]));
        }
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
    fn follows_the_exact_sines_however_time_is_divided() {
        const HERTZ: f64 = 7001.7;
        const APART: [f32; COMPANIONS] = [0.7, -0.4];
        const LANE: usize = 5;
        // In the centre and on the sides.
        const LEVELS: [[f64; 2]; 3] = [[0.5, 0.0], [0.125, 0.25], [0.125, -0.25]];
        let mut stacks = SineStacks::default();
        stacks.tune(LANE, HERTZ, APART, Rate::CLOCK);
        let mut cycles = [0.25, 0.0, 0.6];
        stacks.place(LANE, cycles[0], [cycles[1], cycles[2]]);
        let only = |level: f64| {
            let mut lanes = [0.0; LANES];
            lanes[LANE] = level as f32;
            lanes
        };
        let levels = Levels {
            main: only(LEVELS[0][0]),
            companions: [LEVELS[1], LEVELS[2]].map(|levels| levels.map(only)),
        };
        let hertz = [
            HERTZ,
            HERTZ + f64::from(APART[0]),
            HERTZ + f64::from(APART[1]),
        ];
        let mut time = 0;
        let stretches = [100, 1, 128, 37, 90].into_iter().cycle();
        for stretch in stretches.take(4000) {
            let mut rows = [[0.0; 128]; 2];
            stacks.render(
                &levels,
                stretch as f32 / SAMPLE_RATE as f32,
                rows.each_mut().map(|row| &mut row[..stretch]),
            );
            for index in 0..stretch {
                for (row, side) in rows.iter().zip([0, 1]) {
                    let exact: f64 = (0..3)
                        .map(|tone| LEVELS[tone][side] * (TAU * cycles[tone]).sin())
                        .sum();
                    // The gains arrive at their value during the first stretch.
                    let is_there = time > 0;
                    assert!(
                        !is_there || (f64::from(row[index]) - exact).abs() < 1e-4,
                        "{side} at {time}: {} for {exact}",
                        row[index]
                    );
                }
                for (cycles, hertz) in cycles.iter_mut().zip(hertz) {
                    *cycles = (*cycles + hertz / f64::from(SAMPLE_RATE)).fract();
                }
            }
            time += stretch as u32;
        }
    }
}
