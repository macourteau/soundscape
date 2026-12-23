//! One soft tone that glides from note to note within a phrase.
//!
//! It has no vibrato and no resonances, which would make it resemble a voice.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::{Instrument, Profile};
use crate::{
    audio::{SAMPLE_RATE, StereoMut},
    event::{Note, NoteId},
    music::Music,
};

/// Seconds until a glide has almost reached its note.
const GLIDE: f32 = 0.35;

/// Below this level, 65 dB below full scale, the last phrase is over and a note starts at its own
/// pitch.
const PHRASE_OVER: f64 = 5e-4;

/// 100 dB below full scale.
const SILENT: f64 = 1e-5;

/// Notes above this frequency become quieter, because the ear is more sensitive there.
const MELLOW: f64 = 500.0;

/// The instrument. It plays one note at a time.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Gliding {
    /// The held note, or none once it is released.
    held: Option<NoteId>,
    /// Position in the cycle of the main tone and of its companion, from 0 to 1.
    phase: f64,
    companion: f64,
    /// Cycles per sample, and where they are heading.
    step: Glide,
    target_step: f64,
    level: Glide,
    target_level: f64,
    /// What `target_level` sinks to while the note is held.
    sustained: f64,
    /// Rates of the level's changes, fixed when the note starts.
    attack: f64,
    decay: f64,
    release: f64,
}

/// A value that leaves softly and arrives softly.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
struct Glide {
    leading: f64,
    value: f64,
}

impl Glide {
    const fn at(value: f64) -> Self {
        Self {
            leading: value,
            value,
        }
    }

    /// Moves one sample closer to `target`.
    fn towards(&mut self, target: f64, rate: f64) {
        self.leading += (target - self.leading) * rate;
        self.value += (self.leading - self.value) * rate;
    }

    /// The rate that covers all but 1% of a distance in `seconds`.
    fn rate(seconds: f32) -> f64 {
        -(-6.64 / (f64::from(seconds) * f64::from(SAMPLE_RATE))).exp_m1()
    }
}

impl Instrument for Gliding {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        let frequency = music.frequency(note.pitch);
        self.held = Some(note.id);
        self.target_step = frequency / f64::from(SAMPLE_RATE);
        if self.level.value < PHRASE_OVER {
            self.step = Glide::at(self.target_step);
        }
        let mellow = (MELLOW / frequency).min(1.0).sqrt();
        let strength = f64::from(note.velocity.gain() * profile.level) * mellow;
        self.target_level = strength;
        self.sustained = strength * f64::from(profile.sustain);
        self.attack = Glide::rate(profile.attack);
        self.decay = Glide::rate(profile.decay);
        self.release = Glide::rate(profile.release);
    }

    fn note_off(&mut self, id: NoteId) {
        if self.held == Some(id) {
            self.held = None;
            self.target_level = 0.0;
        }
    }

    fn render(&mut self, profile: &Profile, _music: &Music, out: StereoMut<'_>) {
        if self.is_silent() {
            self.level = Glide::default();
            return;
        }
        let glide = Glide::rate(GLIDE);
        let drift = f64::from(profile.detune) / f64::from(SAMPLE_RATE);
        let held = self.held.is_some();
        let width = f64::from(profile.width);
        // Brightness changes the harmonics by a factor of up to 4 either way.
        let bright = f64::from(4.0 * profile.brightness - 2.0).exp2();
        let [_, second, third, ..] = profile.partials.map(|p| f64::from(p.level) * bright);
        for (left, right) in out.left.iter_mut().zip(out.right.iter_mut()) {
            self.step.towards(self.target_step, glide);
            if held {
                self.target_level += (self.sustained - self.target_level) * self.decay;
                self.level.towards(self.target_level, self.attack);
            } else {
                self.level.towards(0.0, self.release);
            }
            self.phase = (self.phase + self.step.value).fract();
            self.companion = (self.companion + self.step.value + drift).fract();

            // The harmonics follow from the sine itself, without computing another.
            let sine = (self.phase * TAU).sin();
            let twice = 1.0 - 2.0 * sine * sine;
            let thrice = sine * (3.0 - 4.0 * sine * sine);
            let main = sine + twice * second + thrice * third;
            let companion = (self.companion * TAU).sin() * width;
            *left += ((main + companion) * self.level.value) as f32;
            *right += ((main - companion) * self.level.value) as f32;
        }
    }

    fn is_silent(&self) -> bool {
        self.held.is_none() && self.level.value < SILENT && self.level.leading < SILENT
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        audio::{BLOCK, StereoBlock},
        harmony::Pitch,
        instruments::{InstrumentId, listen::Player},
        music::Music,
    };

    const LOW: u8 = 62;
    const HIGH: u8 = 69;

    fn player() -> Player {
        Player::new(InstrumentId::GlidingSine)
    }

    /// The frequency of some whole blocks of sound, from the number of cycles in it.
    fn pitch_of(player: &mut Player, seconds: f64) -> f64 {
        let heard = player.listen(seconds).left;
        let rising: Vec<_> = (1..heard.len())
            .filter(|&i| heard[i - 1] < 0.0 && heard[i] >= 0.0)
            .map(|i| i as f64 - f64::from(heard[i] / (heard[i] - heard[i - 1])))
            .collect();
        let (first, last) = (rising[0], rising[rising.len() - 1]);
        48_000.0 * (rising.len() - 1) as f64 / (last - first)
    }

    fn decibels(ratio: f64) -> f64 {
        20.0 * ratio.log10()
    }

    fn hertz(pitch: u8) -> f64 {
        Music::default().frequency(Pitch(pitch))
    }

    #[test]
    fn first_note_starts_at_its_own_pitch_and_holds_it() {
        let mut player = player();
        player.start(1, HIGH, 100);
        player.listen(0.05);
        for _ in 0..20 {
            let heard = pitch_of(&mut player, 0.2);
            assert!((heard - hertz(HIGH)).abs() < 0.5, "{heard}");
        }
    }

    #[test]
    fn next_note_of_a_phrase_glides_up_without_overshoot() {
        for overlaps in [true, false] {
            let mut player = player();
            player.start(1, LOW, 100);
            player.listen(1.0);
            if !overlaps {
                player.release(1);
            }
            player.start(2, HIGH, 100);
            player.release(1);
            let pitches: Vec<_> = (0..12).map(|_| pitch_of(&mut player, 0.05)).collect();
            assert!(pitches[0] < hertz(LOW) * 1.06, "{pitches:?}");
            assert!(
                (pitches[1]..hertz(HIGH) * 0.98).contains(&pitches[2]),
                "{pitches:?}"
            );
            assert!((pitches[11] - hertz(HIGH)).abs() < 0.5, "{pitches:?}");
            assert!(pitches.windows(2).all(|w| w[1] > w[0] - 0.5), "{pitches:?}");
            assert!(player.listen(1.0).peak() > 0.03, "the second note is held");
        }
    }

    #[test]
    fn new_phrase_does_not_glide_from_the_old_one() {
        let mut player = player();
        player.start(1, LOW, 100);
        player.listen(1.0);
        player.release(1);
        player.listen(6.0);
        assert!(player.is_silent());
        assert!(player.listen(0.1).peak() <= 0.0);
        player.start(2, HIGH, 100);
        player.listen(0.03);
        assert!((pitch_of(&mut player, 0.1) - hertz(HIGH)).abs() < 1.0);
    }

    #[test]
    fn note_swells_and_sinks_back_without_trembling() {
        let mut player = player();
        player.start(1, LOW, 100);
        let onset = player.listen(0.02).peak();
        let levels: Vec<_> = (0..60).map(|_| player.listen(0.1).peak()).collect();
        let peak = levels.iter().copied().fold(0.0, f32::max);
        let top = levels
            .iter()
            .position(|&level| level >= peak)
            .expect("a peak");
        assert!(onset < peak * 0.1);
        assert!((2..12).contains(&top), "{levels:?}");
        assert!(levels[59] < peak * 0.75, "{levels:?}");
        assert!(levels[..top].is_sorted(), "{levels:?}");
        let falls = levels[top + 1..].windows(2).all(|w| w[1] < w[0] * 1.03);
        assert!(falls, "{levels:?}");
    }

    #[test]
    fn nothing_clicks_when_notes_start_change_and_end() {
        let mut player = player();
        player.start(1, HIGH, 127);
        let held = player.listen(2.0).sharpest_bend();
        player.start(2, LOW, 127);
        assert!(player.listen(0.5).sharpest_bend() < held * 1.1);
        player.start(3, HIGH, 127);
        assert!(player.listen(0.5).sharpest_bend() < held * 1.1);
        player.release(3);
        assert!(player.listen(5.0).sharpest_bend() < held * 1.1);
    }

    #[test]
    fn harmonics_follow_the_profile_and_brightness() {
        let mut heard = [0.0, 0.5, 1.0].map(|brightness| {
            let mut player = player();
            player.profile.brightness = brightness;
            player.profile.width = 0.0;
            player.start(1, LOW, 100);
            let heard = player.listen(1.0);
            let [first, second, third] = [1.0, 2.0, 3.0].map(|n| heard.strength(n * hertz(LOW)));
            let mean = heard.left.iter().sum::<f32>() / heard.left.len() as f32;
            assert!(mean.abs() < 1e-3, "{mean}");
            [second / first, third / first]
        });
        let partials = InstrumentId::GlidingSine.definition().profile.partials;
        for (upper, factor) in heard.iter_mut().zip([0.25, 1.0, 4.0]) {
            for (strength, partial) in upper.iter_mut().zip(&partials[1..]) {
                let expected = f64::from(partial.level) * factor;
                assert!(
                    (*strength / expected - 1.0).abs() < 0.02,
                    "{strength} {expected}"
                );
            }
        }
    }

    #[test]
    fn sound_drifts_slowly_between_the_ears() {
        let mut player = player();
        player.start(1, LOW, 100);
        player.listen(2.0);
        let balance: Vec<_> = (0..60)
            .map(|_| {
                let heard = player.listen(0.1);
                decibels(heard.strength_right(hertz(LOW)) / heard.strength(hertz(LOW)))
            })
            .collect();
        let widest = balance.iter().copied().fold(f64::MIN, f64::max);
        let narrowest = balance.iter().copied().fold(f64::MAX, f64::min);
        // The companion is 0.15 times as strong: once added and once taken away.
        let expected = decibels(1.15 / 0.85);
        assert!((widest - expected).abs() < 0.2, "{balance:?}");
        assert!((narrowest + expected).abs() < 0.2, "{balance:?}");
        let crossings = balance.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
        assert!((2..=3).contains(&crossings), "{crossings} in 6 seconds");
    }

    #[test]
    fn high_notes_are_quieter() {
        let peak = |pitch: u8| {
            let mut player = player();
            player.start(1, pitch, 100);
            player.listen(1.0).peak()
        };
        assert!((peak(48) / peak(LOW) - 1.0).abs() < 0.05);
        let high = peak(86) / peak(LOW);
        assert!((0.6..0.7).contains(&high), "{high}");
    }

    #[test]
    fn restored_instrument_continues_exactly() {
        let mut original = player();
        original.start(1, LOW, 100);
        original.listen(1.0);
        original.start(2, HIGH, 100);
        original.listen(0.1);
        let expected = original.clone().listen(1.0);
        original.restore();
        assert_eq!(original.listen(1.0), expected);
    }

    #[test]
    fn extreme_notes_and_settings_stay_in_bounds() {
        for (pitch, velocity, brightness) in [(0, 127, 1.0), (127, 127, 1.0), (127, 1, 0.0)] {
            let mut player = player();
            player.profile.brightness = brightness;
            player.start(1, pitch, velocity);
            player.start(2, 127 - pitch, velocity);
            assert!(player.listen(3.0).peak() < 0.5);
        }
    }

    #[test]
    fn allocates_nothing_while_playing() {
        let mut player = player();
        let mut block = StereoBlock::SILENCE;
        let allocations = allocation_counter::measure(|| {
            for index in 0..4 {
                player.start(index, LOW, 100);
                let out = block.slice_mut(0..BLOCK);
                let instrument = player.instrument.get_mut();
                instrument.render(&player.profile, &player.music, out);
                player.release(index);
            }
        });
        assert_eq!(allocations.count_total, 0);
    }
}
