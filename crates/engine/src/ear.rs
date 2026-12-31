//! Hears where other sounds should make room.

use serde::{Deserialize, Serialize};

use crate::{
    audio::{BLOCK, Rate, SAMPLE_RATE, flush},
    dsp::{Pair, StateVariable, TwoSamples, both, ease, warped},
};

/// The band in which others yield to a sound, in hertz, and its width. This is where leads and bells
/// have their notes and first overtones.
pub const ROOM_FOR_LEADS: (f32, f32) = (700.0, 0.6);

/// The levels at which others begin to yield and at which they yield as far as they can: the mean
/// square of both channels in decibels, so a full-scale sine has -3.
const FROM: f32 = -48.0;
const TO: f32 = -36.0;
/// How many decibels they yield then.
const MOST: f32 = 3.0;
/// Seconds until 63% of the way is done. It opens as softly as leads and bells swell.
const ATTACK: f32 = 0.15;
/// Seconds until 63% of it is undone, not counting the attack. It stays open through the rests of a
/// phrase, or the others would pulse with the notes.
const RELEASE: f32 = 2.0;

/// Below this many decibels, nobody hears that something yields.
const UNHEARD: f32 = 0.004;

/// Hears [one band](ROOM_FOR_LEADS) of a sound and decides how far others yield to it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ear {
    filter: StateVariable,
    /// What the level asks for, in decibels. It rises at once and falls with the release.
    held: f32,
    /// What is yielded, which follows with the attack.
    yielded: f32,
}

impl Ear {
    /// One that has heard only silence.
    #[must_use]
    pub fn new(rate: Rate) -> Self {
        let (frequency, q) = ROOM_FOR_LEADS;
        let filter = StateVariable::from_prototype(warped(frequency, rate), 1.0 / f64::from(q));
        Self {
            filter,
            held: 0.0,
            yielded: 0.0,
        }
    }

    /// Hears one block, or as many samples as last that long, and returns the decibels to yield at its
    /// end. Both sides have the same length.
    pub fn follow(&mut self, left: &[f32], right: &[f32]) -> f32 {
        let samples = left.len();
        // What is heard lies around the frequency. There is nothing of the input or of what lies below.
        let mix = [0.0, 1.0 / f64::from(ROOM_FOR_LEADS.1), 0.0];
        let two = TwoSamples::new(&self.filter, &mix);
        let mut state = self.filter.state();
        let mut power = Pair::splat(0.0);
        let (left, odd_left) = left.as_chunks::<2>();
        let (right, odd_right) = right.as_chunks::<2>();
        for (left, right) in left.iter().zip(right) {
            let pairs = [0, 1].map(|i| Pair::from([left[i], right[i]].map(f64::from)));
            let [first, second] = two.step(&mut state, pairs);
            power = power + (first * first + second * second);
        }
        self.filter.set_state(state);
        let mut power: f64 = power.lanes().iter().sum();
        for (&left, &right) in odd_left.iter().zip(odd_right) {
            let input = [left, right].map(f64::from);
            let [around, _] = self.filter.step(input);
            let heard = both(|side| mix[1] * around[side]);
            power += heard[0] * heard[0] + heard[1] * heard[1];
        }
        self.filter.flush();
        let power = power / (2 * samples) as f64;
        // Silence has a level too.
        let level = 10.0 * (power as f32 + 1e-12).log10();
        let wanted = MOST * ease(((level - FROM) / (TO - FROM)).clamp(0.0, 1.0));
        let released = wanted + (self.held - wanted) * kept(RELEASE);
        self.held = flush(released.max(wanted));
        let distance = self.yielded - self.held;
        self.yielded = flush(self.held + distance * kept(ATTACK));
        self.yielded
    }

    /// Whether nothing yields, nor will while there is silence.
    #[must_use]
    pub fn rests(&self) -> bool {
        self.held.max(self.yielded) < UNHEARD
    }
}

/// How much of a distance is left after one block, for a time constant in seconds.
fn kept(seconds: f32) -> f32 {
    (-(BLOCK as f32) / (seconds * SAMPLE_RATE as f32)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::StereoBlock,
        test_sound::{scaled, sine},
    };

    /// The decibels to yield after every block of a sound.
    fn yielded(rate: Rate, sound: impl Iterator<Item = StereoBlock>) -> Vec<f32> {
        let mut ear = Ear::new(rate);
        sound
            .map(|block| ear.follow(&block.left, &block.right))
            .collect()
    }

    fn last(values: &[f32]) -> f32 {
        *values.last().expect("there are some")
    }

    /// A sine whose mean square is this many decibels.
    fn tone(hertz: f64, level: f32, seconds: f64) -> impl Iterator<Item = StereoBlock> {
        scaled(
            sine(hertz, seconds),
            10.0_f32.powf(level / 20.0) * std::f32::consts::SQRT_2,
        )
    }

    #[test]
    fn others_yield_only_to_sound_in_the_band() {
        for (hertz, level, expected) in [
            (700.0, TO, MOST),
            // A quieter sound gets less room, and one below the range none.
            (700.0, f32::midpoint(FROM, TO), MOST / 2.0),
            (700.0, FROM - 1.0, 0.0),
            (30.0, TO, 0.0),
            (15_000.0, TO, 0.0),
        ] {
            let heard = last(&yielded(Rate::CLOCK, tone(hertz, level, 4.0)));
            assert!(
                (heard - expected).abs() < 0.1,
                "{hertz} Hz at {level}: {heard}"
            );
        }
    }

    #[test]
    fn the_last_sample_of_a_block_with_an_odd_number_is_heard() {
        let rate = Rate::new(44_100).expect("in the range");
        let mut click = StereoBlock::SILENCE;
        click.silence(117);
        click.left[116] = 1.0;
        assert!(last(&yielded(rate, std::iter::once(click))) > 0.0);
    }

    #[test]
    fn others_do_not_pulse_with_quick_notes() {
        for rate in [4.0, 8.0, 16.0] {
            // Notes that start at once and are gone before the next one.
            let mut time = 0.0;
            let notes = sine(700.0, 12.0).map(|mut block| {
                for (left, right) in block.left.iter_mut().zip(&mut block.right) {
                    let level = 0.024 * (-6.0 * (time * rate % 1.0) as f32).exp();
                    (*left, *right) = (*left * level, *right * level);
                    time += 1.0 / f64::from(SAMPLE_RATE);
                }
                block
            });
            let heard = yielded(Rate::CLOCK, notes);
            let steady = &heard[heard.len() / 2..];
            let [low, high] = [f32::min, f32::max]
                .map(|choose| steady.iter().copied().reduce(choose).expect("some"));
            println!("{rate} per second: {low} to {high}");
            assert!((1.0..MOST).contains(&low), "{rate} per second: {low}");
            assert!(high - low < 0.25, "{rate} per second: {low} to {high}");
        }
    }

    #[test]
    fn attack_and_release_take_the_time_that_is_set() {
        let heard = yielded(Rate::CLOCK, tone(700.0, TO, 2.0).chain(sine(0.0, 12.0)));
        let second = SAMPLE_RATE as usize / BLOCK;
        let (rise, fall) = heard.split_at(2 * second);
        let time = |blocks: Option<usize>| blocks.expect("it is met") as f32 / second as f32;
        let attack = time(rise.iter().position(|&yielded| yielded > MOST * 0.632));
        let release = time(fall.iter().position(|&yielded| yielded < MOST * 0.368));
        assert!((attack - ATTACK).abs() < 0.03, "{attack}");
        assert!((release - RELEASE - ATTACK).abs() < 0.1, "{release}");
        assert!(last(&heard) < 0.02);
    }

    #[test]
    fn nothing_is_left_after_a_long_silence() {
        let mut ear = Ear::new(Rate::CLOCK);
        for block in sine(700.0, 1.0).chain(sine(0.0, 200.0)) {
            ear.follow(&block.left, &block.right);
            assert!(!ear.held.is_subnormal() && !ear.yielded.is_subnormal());
        }
        assert_eq!([ear.held, ear.yielded], [0.0; 2]);
    }
}
