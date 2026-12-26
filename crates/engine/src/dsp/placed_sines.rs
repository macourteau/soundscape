use std::{array, f64::consts::TAU};

use serde::{Deserialize, Serialize};

use super::sum;
use crate::audio::{Rate, flush};

/// As many as a vector instruction computes at a time.
const LANES: usize = 4;

/// Energy of four tones, 120 dB below full scale, at which they end.
const SILENT: f32 = 1e-12;

/// Where a tone is heard. The side signal is added on the left and taken away on the right.
///
/// On a single speaker the side signal is gone and the tone itself stays, so no tone can vanish or
/// pulse there, whatever its place.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Place {
    /// From -1, on the right only, to 1, on the left only.
    pub(crate) left: f32,
    /// How far the left is ahead of the right, as with two microphones at different distances.
    pub(crate) ahead: f32,
}

/// Four sines that fade by themselves, like [`DecayingSines`](super::DecayingSines), but each with
/// its own [`Place`], and with any start. They can also be struck or driven again while they ring.
///
/// They cost about a third more, and nothing once they have faded.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct PlacedSines {
    x: [f32; LANES],
    y: [f32; LANES],
    /// One sample's turn and decay.
    turn_x: [f32; LANES],
    turn_y: [f32; LANES],
    /// Shares of `y` and `x` in the side signal.
    left: [f32; LANES],
    ahead: [f32; LANES],
}

impl PlacedSines {
    /// How many sines there are.
    pub(crate) const COUNT: usize = LANES;

    /// Sets the frequency, how fast the tone fades, in nepers (8.7 dB) per second, and its place.
    /// A tone that rings goes on from where it is.
    pub(crate) fn tune(&mut self, lane: usize, hertz: f64, damping: f32, place: Place, rate: Rate) {
        let rate = f64::from(rate.hertz());
        let angle = hertz / rate * TAU;
        let decay = (-f64::from(damping) / rate).exp();
        self.turn_x[lane] = (angle.cos() * decay) as f32;
        self.turn_y[lane] = (angle.sin() * decay) as f32;
        self.left[lane] = place.left;
        self.ahead[lane] = place.ahead;
    }

    /// Adds a tone to what rings in this lane: `[level, 0]` starts at the beginning of its cycle,
    /// `[0, level]` a quarter of a cycle later.
    pub(crate) fn strike(&mut self, lane: usize, [x, y]: [f32; 2]) {
        self.x[lane] += x;
        self.y[lane] += y;
    }

    /// Lets all four fade faster from now on, by some more nepers per second.
    pub(crate) fn damp(&mut self, damping: f32, rate: Rate) {
        let decay = (-damping / rate.hertz() as f32).exp();
        self.turn_x = self.turn_x.map(|turn| turn * decay);
        self.turn_y = self.turn_y.map(|turn| turn * decay);
    }

    /// Adds the next samples of a few groups to the middle and the side signal.
    ///
    /// A group has to wait for its last sample before it can compute the next one. Several groups
    /// in one loop use that time for each other, so they cost hardly more than one.
    pub(crate) fn render<const GROUPS: usize>(
        groups: &mut [Self; GROUPS],
        middle: &mut [f32],
        side: &mut [f32],
    ) {
        if groups.iter().all(Self::is_silent) {
            return;
        }
        let mut tones = *groups;
        for (middle, side) in middle.iter_mut().zip(side) {
            let (mut lanes, mut sides) = ([0.0; LANES], [0.0; LANES]);
            for tones in &mut tones {
                tones.advance();
                tones.add_to(&mut lanes, &mut sides);
            }
            *middle += sum(lanes);
            *side += sum(sides);
        }
        *groups = tones.map(Self::settled);
    }

    /// The same while a sound sets the tones in motion, each as strongly as its frequency is in it.
    /// Each tone takes a share of every sample.
    pub(crate) fn render_driven<const GROUPS: usize>(
        groups: &mut [Self; GROUPS],
        input: &[f32],
        shares: &[[f32; LANES]; GROUPS],
        middle: &mut [f32],
        side: &mut [f32],
    ) {
        let mut tones = *groups;
        for ((&input, middle), side) in input.iter().zip(middle).zip(side) {
            let (mut lanes, mut sides) = ([0.0; LANES], [0.0; LANES]);
            for (tones, shares) in tones.iter_mut().zip(shares) {
                tones.advance();
                for (y, share) in tones.y.iter_mut().zip(shares) {
                    *y += input * share;
                }
                tones.add_to(&mut lanes, &mut sides);
            }
            *middle += sum(lanes);
            *side += sum(sides);
        }
        *groups = tones.map(Self::settled);
    }

    #[inline]
    fn advance(&mut self) {
        for lane in 0..LANES {
            let (x, y) = (self.x[lane], self.y[lane]);
            self.x[lane] = x * self.turn_x[lane] - y * self.turn_y[lane];
            self.y[lane] = x * self.turn_y[lane] + y * self.turn_x[lane];
        }
    }

    #[inline]
    fn add_to(&self, middle: &mut [f32; LANES], side: &mut [f32; LANES]) {
        for lane in 0..LANES {
            middle[lane] += self.y[lane];
            side[lane] += self.y[lane] * self.left[lane] + self.x[lane] * self.ahead[lane];
        }
    }

    /// The same without tones that would end in denormal numbers.
    fn settled(mut self) -> Self {
        self.x = self.x.map(flush);
        self.y = self.y.map(flush);
        if self.energy() < SILENT {
            self.x = [0.0; LANES];
            self.y = [0.0; LANES];
        }
        self
    }

    /// The sum of the squared levels of the tones.
    pub(crate) fn energy(&self) -> f32 {
        sum(array::from_fn(|lane| {
            self.x[lane] * self.x[lane] + self.y[lane] * self.y[lane]
        }))
    }

    pub(crate) fn is_silent(&self) -> bool {
        self.energy() <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::SAMPLE_RATE;

    fn play(tones: &mut PlacedSines, samples: usize) -> [Vec<f32>; 2] {
        let mut heard = [vec![0.0; samples], vec![0.0; samples]];
        let [middle, side] = &mut heard;
        let mut groups = [*tones];
        PlacedSines::render(&mut groups, middle, side);
        [*tones] = groups;
        heard
    }

    #[test]
    fn tone_keeps_its_frequency_fades_at_its_rate_and_ends() {
        let mut tones = PlacedSines::default();
        tones.tune(1, 440.0, 2.0, Place::default(), Rate::CLOCK);
        tones.strike(1, [0.5, 0.0]);
        let [middle, side] = play(&mut tones, SAMPLE_RATE as usize);
        for (index, &sample) in middle.iter().enumerate().step_by(997) {
            let seconds = (index + 1) as f64 / f64::from(SAMPLE_RATE);
            let expected = 0.5 * (-2.0 * seconds).exp() * (seconds * 440.0 * TAU).sin();
            assert!((f64::from(sample) - expected).abs() < 1e-3, "{index}");
        }
        assert!(side.iter().all(|&sample| sample == 0.0));
        tones.damp(60.0, Rate::CLOCK);
        play(&mut tones, SAMPLE_RATE as usize);
        assert!(tones.is_silent());
        assert!(play(&mut tones, 9)[0].iter().all(|&sample| sample == 0.0));
    }

    #[test]
    fn place_leaves_the_middle_as_it_is() {
        let heard = |place| {
            let mut tones = PlacedSines::default();
            tones.tune(0, 300.0, 0.0, place, Rate::CLOCK);
            tones.strike(0, [1.0, 0.0]);
            play(&mut tones, 4800)
        };
        let [plain, _] = heard(Place::default());
        let power = |samples: &[f32]| samples.iter().map(|s| s * s).sum::<f32>();
        for (left, ahead) in [(0.5, 0.0), (0.0, 0.5), (-0.3, 0.4)] {
            let [middle, side] = heard(Place { left, ahead });
            assert_eq!(middle, plain);
            let share = (power(&side) / power(&middle)).sqrt();
            assert!((share - left.hypot(ahead)).abs() < 1e-3, "{share}");
        }
    }

    #[test]
    fn sound_sets_only_tones_of_its_own_frequency_in_motion() {
        let mut tones = PlacedSines::default();
        for (lane, hertz) in [440.0, 466.0].into_iter().enumerate() {
            tones.tune(lane, hertz, 0.3, Place::default(), Rate::CLOCK);
        }
        let step = 440.0 * TAU / f64::from(SAMPLE_RATE);
        let input: Vec<_> = (0..SAMPLE_RATE)
            .map(|index| (f64::from(index) * step).sin() as f32)
            .collect();
        let mut heard = [vec![0.0; input.len()], vec![0.0; input.len()]];
        let [middle, side] = &mut heard;
        let mut groups = [tones];
        PlacedSines::render_driven(&mut groups, &input, &[[1e-5; 4]], middle, side);
        let [tones] = groups;
        let level = |lane: usize| tones.x[lane].hypot(tones.y[lane]);
        assert!(level(0) > 20.0 * level(1), "{} {}", level(0), level(1));
    }
}
