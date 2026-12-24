//! One soft tone that glides from note to note within a phrase.
//!
//! It has no vibrato and no resonances, which would make it resemble a voice.

use serde::{Deserialize, Serialize};

use super::{Instrument, Profile};
use crate::{
    audio::{BLOCK, SAMPLE_RATE, StereoMut},
    dsp::{Adsr, Envelope, Glide, sine},
    event::{Note, NoteId},
    music::Music,
};

/// Below this level, 40 dB below its peak, a phrase is over, and the next note starts at its own
/// pitch.
pub(super) const PHRASE_OVER: f32 = 0.01;

/// The gain of a note. High ones become quieter, because the ear is more sensitive there.
pub(super) fn mellow(hertz: f32) -> f32 {
    const MELLOW: f32 = 500.0;
    (MELLOW / hertz).min(1.0).sqrt()
}

/// The instrument. It plays one note at a time.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Gliding {
    /// The held note, or none once it is released.
    held: Option<NoteId>,
    envelope: Envelope,
    /// Frequency in hertz, and where it is heading.
    pitch: Glide,
    note: f32,
    /// Level of the note at the top of its envelope, and where it is heading.
    strength: Glide,
    velocity: f32,
    /// Gain at the last sample rendered.
    gain: f32,
    /// Position in the cycle of the main tone and of its companion, from 0 to 1.
    phase: f64,
    companion: f64,
}

impl Instrument for Gliding {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        self.held = Some(note.id);
        self.note = music.frequency(note.pitch) as f32;
        self.velocity = note.velocity.gain() * profile.level;
        if self.envelope.level() < PHRASE_OVER {
            self.pitch = Glide::at(self.note);
            self.strength = Glide::at(self.velocity);
        }
        self.envelope.start(Adsr {
            attack: profile.attack,
            decay: profile.decay,
            sustain: profile.sustain,
            release: profile.release,
        });
    }

    fn note_off(&mut self, id: NoteId) {
        if self.held == Some(id) {
            self.held = None;
            self.envelope.release();
        }
    }

    fn render(&mut self, profile: &Profile, _music: &Music, out: StereoMut<'_>) {
        if self.is_silent() {
            return;
        }
        let samples = out.left.len();
        let mut pitch = self.pitch.value();
        let mut gain = self.gain;
        let target = self.pitch.towards(self.note, profile.glide, samples);
        self.gain = self.envelope.advance(samples)
            * self.strength.towards(self.velocity, profile.glide, samples)
            * mellow(target);
        let pitch_step = (target - pitch) / samples as f32;
        let gain_step = (self.gain - gain) / samples as f32;

        let filter = profile.filter(0.0);
        let [_, second, third, ..] = profile.partials;
        let harmonic =
            |level: f32, ratio: f32| level * filter.gain(target * ratio) / filter.gain(target);
        let (second, third) = (harmonic(second.level, 2.0), harmonic(third.level, 3.0));

        // Where the tones are has to be found one sample after the other. What they sound like is
        // left to a loop of its own, which can use vector instructions.
        let mut places = [[0.0; 3]; BLOCK];
        for place in &mut places[..samples] {
            pitch += pitch_step;
            gain += gain_step;
            let turn = |hertz: f32| f64::from(hertz) / f64::from(SAMPLE_RATE);
            self.phase = (self.phase + turn(pitch)).fract();
            self.companion = (self.companion + turn(pitch + profile.detune)).fract();
            *place = [self.phase as f32, self.companion as f32, gain];
        }
        let sides = out.left.iter_mut().zip(out.right);
        for ((left, right), &[phase, companion, gain]) in sides.zip(&places) {
            // The harmonics follow from the sine itself, without computing another.
            let once = sine(phase);
            let twice = 1.0 - 2.0 * once * once;
            let thrice = once * (3.0 - 4.0 * once * once);
            let main = once + twice * second + thrice * third;
            let companion = sine(companion) * profile.width;
            *left += (main + companion) * gain;
            *right += (main - companion) * gain;
        }
    }

    fn is_silent(&self) -> bool {
        self.envelope.is_silent()
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        harmony::Pitch,
        instruments::{InstrumentId, testing::Player},
        music::Music,
    };

    const LOW: u8 = 62;
    const HIGH: u8 = 69;

    fn player() -> Player {
        Player::new(InstrumentId::GlidingSine)
    }

    /// The frequency of some whole blocks of sound, from the number of cycles in it.
    fn pitch_of(player: &mut Player, seconds: f32) -> f64 {
        let heard = player.play(seconds).left;
        let rising: Vec<_> = (1..heard.len())
            .filter(|&i| heard[i - 1] < 0.0 && heard[i] >= 0.0)
            .map(|i| i as f64 - f64::from(heard[i] / (heard[i] - heard[i - 1])))
            .collect();
        let (first, last) = (rising[0], rising[rising.len() - 1]);
        48_000.0 * (rising.len() - 1) as f64 / (last - first)
    }

    fn decibels(ratio: f32) -> f32 {
        20.0 * ratio.log10()
    }

    fn hertz(pitch: u8) -> f64 {
        Music::default().frequency(Pitch(pitch))
    }

    #[test]
    fn first_note_starts_at_its_own_pitch_and_holds_it() {
        let mut player = player();
        player.strike(HIGH, 100);
        player.play(0.05);
        for _ in 0..20 {
            let heard = pitch_of(&mut player, 0.2);
            assert!((heard - hertz(HIGH)).abs() < 0.5, "{heard}");
        }
    }

    #[test]
    fn next_note_of_a_phrase_glides_up_without_overshoot() {
        for overlaps in [true, false] {
            let mut player = player();
            player.strike(LOW, 100);
            player.play(1.0);
            if !overlaps {
                player.release(LOW);
            }
            player.strike(HIGH, 100);
            player.release(LOW);
            let pitches: Vec<_> = (0..12).map(|_| pitch_of(&mut player, 0.05)).collect();
            assert!(pitches[0] < hertz(LOW) * 1.06, "{pitches:?}");
            assert!(
                (pitches[1]..hertz(HIGH) * 0.98).contains(&pitches[2]),
                "{pitches:?}"
            );
            assert!((pitches[11] - hertz(HIGH)).abs() < 0.5, "{pitches:?}");
            assert!(pitches.windows(2).all(|w| w[1] > w[0] - 0.5), "{pitches:?}");
            assert!(player.play(1.0).peak() > 0.03, "the second note is held");
        }
    }

    #[test]
    fn new_phrase_does_not_glide_from_the_old_one() {
        let mut player = player();
        player.strike(LOW, 100);
        player.play(1.0);
        player.release(LOW);
        player.play(6.0);
        assert!(player.is_silent());
        assert!(player.play(0.1).peak() <= 0.0);
        player.strike(HIGH, 100);
        player.play(0.03);
        assert!((pitch_of(&mut player, 0.1) - hertz(HIGH)).abs() < 1.0);
    }

    #[test]
    fn note_swells_and_sinks_back_without_trembling() {
        let mut player = player();
        player.strike(LOW, 100);
        let onset = player.play(0.02).peak();
        let levels: Vec<_> = (0..60).map(|_| player.play(0.1).peak()).collect();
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
        let depth = player.play(20.0).tremble();
        assert!(depth < 0.01, "{depth}");
    }

    #[test]
    fn nothing_clicks_when_notes_start_change_and_end() {
        let mut player = player();
        player.strike(HIGH, 127);
        let attack = player.play(1.0).sharpest_bend();
        let held = player.play(1.0).sharpest_bend();
        assert!(attack < held * 1.2, "{attack} {held}");
        player.strike(LOW, 127);
        assert!(player.play(0.5).sharpest_bend() < held * 1.1);
        player.strike(HIGH, 127);
        assert!(player.play(0.5).sharpest_bend() < held * 1.1);
        player.release(HIGH);
        assert!(player.play(5.0).sharpest_bend() < held * 1.1);
    }

    #[test]
    fn brightness_opens_the_harmonics() {
        let [dark, medium, bright] = [0.0, 0.5, 1.0].map(|brightness| {
            let mut player = player();
            player.profile.brightness = brightness;
            player.profile.width = 0.0;
            player.strike(LOW, 100);
            let heard = player.play(1.0);
            let mean = heard.left.iter().sum::<f32>() / heard.left.len() as f32;
            assert!(mean.abs() < 1e-3, "{mean}");
            let [first, second, third] = [1.0, 2.0, 3.0].map(|n| heard.amplitude(n * hertz(LOW)));
            [second / first, third / first]
        });
        for harmonic in 0..2 {
            assert!(
                dark[harmonic] < medium[harmonic] * 0.5,
                "{dark:?} {medium:?}"
            );
            assert!(
                bright[harmonic] > medium[harmonic] * 1.2,
                "{medium:?} {bright:?}"
            );
        }
        // As in the profile, once the filter is open.
        assert!((bright[0] - 0.25).abs() < 0.01, "{bright:?}");
        assert!((bright[1] - 0.15).abs() < 0.01, "{bright:?}");
        assert!((0.1..0.25).contains(&medium[0]), "{medium:?}");
        assert!((0.02..0.1).contains(&medium[1]), "{medium:?}");
    }

    #[test]
    fn sound_drifts_slowly_between_the_ears() {
        let mut player = player();
        player.strike(LOW, 100);
        player.play(2.0);
        let balance: Vec<_> = (0..60)
            .map(|_| {
                let heard = player.play(0.1);
                decibels(heard.swapped().amplitude(hertz(LOW)) / heard.amplitude(hertz(LOW)))
            })
            .collect();
        let widest = balance.iter().copied().fold(f32::MIN, f32::max);
        let narrowest = balance.iter().copied().fold(f32::MAX, f32::min);
        // The companion is 0.15 times as strong: once added and once taken away.
        let expected = decibels(1.15 / 0.85);
        assert!((widest - expected).abs() < 0.2, "{balance:?}");
        assert!((narrowest + expected).abs() < 0.2, "{balance:?}");
        let crossings = balance.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
        assert!((2..=3).contains(&crossings), "{crossings} in 6 seconds");
    }

    #[test]
    fn typical_phrase_is_as_loud_as_other_elements() {
        let mut player = player();
        let mut heard = player.play(0.0);
        for pitch in [69, 72, 77, 74, 69, 72] {
            player.strike(pitch, 100);
            heard = heard.then(player.play(2.0));
        }
        let loudness = heard.loudness();
        assert!((-24.5..-21.5).contains(&loudness), "{loudness}");
    }

    #[test]
    fn high_notes_are_quieter() {
        let peak = |pitch: u8| {
            let mut player = player();
            player.strike(pitch, 100);
            player.play(1.0).peak()
        };
        assert!((peak(48) / peak(LOW) - 1.0).abs() < 0.05);
        let high = peak(86) / peak(LOW);
        assert!((0.6..0.7).contains(&high), "{high}");
    }
}
