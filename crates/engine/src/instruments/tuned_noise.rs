//! Noise that sounds only around the notes of the chord.
//!
//! Every pitch class has a few resonators, one for each partial of the profile. Those in the chord
//! are heard. When the chord changes, leaving notes fade while entering ones appear, so that no
//! pitch ever slides.

use std::array;

use serde::{Deserialize, Serialize};

use super::{
    Definition, Drift, Instrument, PARTIALS, Partial, Profile, held_note::HeldNote, noise::ahead,
};
use crate::{
    audio::{MOST, StereoMut},
    dsp::{BANDS, Glide, LowPasses, Resonators, Swells, Tuning, WhiteNoise, spread},
    element::Element,
    event::{Note, NoteId},
    harmony::Pitch,
    music::Music,
};

/// How tuned noise drifts.
const DRIFT: Drift = Drift {
    cutoff: 0.4,
    motion: 0.15,
    motion_time: 0.4,
    ..Drift::NONE
};

/// Air that carries a hint of the chord. Its upper octaves are weak, because they are heard as hiss
/// and not as notes.
pub(super) const AIRY: Definition = Definition {
    element: Element::TunedNoise,
    profile: Profile {
        level: 0.123,
        attack: 5.0,
        release: 6.0,
        partials: bands([(1.0, 1.0), (2.0, 0.8), (4.0, 0.45), (8.0, 0.18)], NO_BANDS),
        cutoff: 1800.0,
        motion: 0.5,
        motion_time: 24.0,
        width: 0.9,
        reverb_send: 0.25,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Bands that ring like the rims of glasses.
pub(super) const GLASSY: Definition = Definition {
    element: Element::TunedNoise,
    profile: Profile {
        level: 0.118,
        attack: 6.0,
        release: 7.0,
        partials: bands(NO_BANDS, [(1.0, 0.5), (2.0, 1.0), (4.0, 0.6), (8.0, 0.2)]),
        cutoff: 2400.0,
        motion: 0.4,
        motion_time: 30.0,
        width: 0.9,
        reverb_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Air from another room: dark, with half of it an octave lower. Its octaves shift against each other
/// like wind that turns, and it stays a little below the others.
pub(super) const NIGHT_AIR: Definition = Definition {
    element: Element::TunedNoise,
    profile: Profile {
        level: 0.158,
        attack: 6.0,
        release: 7.0,
        partials: bands([(1.0, 1.0), (2.0, 0.5), (4.0, 0.2), (0.5, 0.8)], NO_BANDS),
        cutoff: 700.0,
        motion: 0.5,
        motion_time: 28.0,
        gusts: 0.5,
        width: 0.8,
        reverb_send: 0.25,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A wind harp: tones that take turns, with a fifth in every note.
pub(super) const AEOLIAN: Definition = Definition {
    element: Element::TunedNoise,
    profile: Profile {
        level: 0.125,
        attack: 6.0,
        release: 7.0,
        partials: bands(NO_BANDS, [(1.0, 0.7), (2.0, 1.0), (4.0, 0.4), (3.0, 0.6)]),
        cutoff: 1600.0,
        motion: 0.75,
        motion_time: 36.0,
        width: 1.0,
        reverb_send: 0.5,
        ..Profile::PLAIN
    },
    drift: Drift {
        cutoff: 0.2,
        motion_time: 0.4,
        ..Drift::NONE
    },
    effects: &[],
};

/// A thin shimmer an octave above the other tones. It has no glare, because what lies above 2 kHz is
/// faint.
pub(super) const FROST: Definition = Definition {
    element: Element::TunedNoise,
    profile: Profile {
        level: 0.094,
        attack: 6.0,
        release: 7.0,
        partials: bands(
            NO_BANDS,
            [(1.0, 0.05), (2.0, 1.0), (4.0, 0.85), (8.0, 0.06)],
        ),
        cutoff: 2400.0,
        motion: 0.4,
        motion_time: 24.0,
        width: 1.0,
        reverb_send: 0.55,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Widths of the bands in hertz: air, and tones that ring. The first partials of the profile are
/// the bands of the one, and those after them the bands of the other.
///
/// One becomes the other by way of their levels. Noise trembles at rates up to the width of its
/// band, so nothing may be between 1 and about 50 Hz wide.
const WIDTHS: [f32; 2] = [70.0, 0.3];

/// Far from its middle, a band falls like two low-passes.
const SKIRTS: LowPasses = LowPasses {
    stages: 2,
    corner: WIDTHS[0],
};

/// The lowest band of any pitch class lies in the octave above this pitch.
const LOWEST: Pitch = Pitch(57);

/// Seconds in which a note of a new chord appears.
const FOLLOW: f32 = 5.0;

/// Presence at which a pitch class has gone.
const ABSENT: f32 = 1e-5;

/// Picks the [`WhiteNoise`].
const SOURCE: u8 = 2;

/// The ratios and levels of the bands of one width.
type Bands = [(f32, f32); BANDS];

const NO_BANDS: Bands = [(0.0, 0.0); BANDS];

/// The partials of a profile, for each of [`WIDTHS`]. Octaves of the note keep their places in all
/// profiles, so that they last while one instrument becomes another.
const fn bands(air: Bands, ringing: Bands) -> [Partial; PARTIALS] {
    let mut partials = [Partial::NONE; PARTIALS];
    let mut index = 0;
    while index < BANDS {
        partials[index] = Partial::steady(air[index].0, air[index].1);
        partials[index + BANDS] = Partial::steady(ringing[index].0, ringing[index].1);
        index += 1;
    }
    partials
}

/// The instrument. It ignores the pitch of the note and follows the harmony.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct TunedNoise {
    note: HeldNote,
    /// How far ahead of the time the note reads the noise, in ticks.
    ahead: u64,
    swells: Swells,
    classes: [Class; 12],
}

/// One pitch class.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Class {
    /// From 0, not in the chord, to 1.
    presence: Glide,
    /// For each of [`WIDTHS`].
    bands: [Resonators; WIDTHS.len()],
}

impl Instrument for TunedNoise {
    fn note_on(&mut self, note: Note, profile: &Profile, _music: &Music) {
        self.note.start(note, profile);
        self.ahead = ahead(note.id);
    }

    fn note_off(&mut self, id: NoteId) {
        self.note.release(id);
    }

    fn render(&mut self, profile: &Profile, music: &Music, out: StereoMut<'_>) {
        if self.is_silent() {
            return;
        }
        let samples = out.left.len();
        let [near, far] = spread(profile.width);
        let mut input = [[0.0; 2]; MOST];
        let start = music.transport.time() + self.ahead;
        let mut noise = WhiteNoise::new(SOURCE, start, music.rate, SKIRTS);
        for input in &mut input[..samples] {
            let [a, b] = noise.draw();
            *input = [a * near + b * far, b * near + a * far];
        }

        self.swells.advance(profile.motion_time, out.ticks);
        let filter = profile.filter(0.0);
        let level = self.note.advance(profile, out.ticks);

        let chord = music.harmony.chord.tones;
        let mut power = 0.0;
        for (pitch, class) in (LOWEST.0..).map(Pitch).zip(&mut self.classes) {
            let target = if chord.contains(pitch.class()) {
                1.0
            } else {
                0.0
            };
            let presence = class.presence.towards(target, FOLLOW, out.ticks);
            power += presence * presence;
        }
        // Chords of more notes are not louder.
        let level = level / power.max(1.0).sqrt();
        // An octave of all notes together. The swells before these belong to the single notes.
        let gusts: [f32; BANDS] =
            array::from_fn(|band| self.swells.gain(12 * BANDS + band, profile.gusts));

        let presences = self.classes.each_ref().map(|class| class.presence.value());
        for (index, class) in self.classes.iter_mut().enumerate() {
            let pitch = Pitch(LOWEST.0 + index as u8);
            let presence = presences[index];
            let above = presences.get(index + 1).copied().unwrap_or(0.0);
            let below = presences[(index + 11) % 12];
            if presence < ABSENT && !chord.contains(pitch.class()) {
                // Emptied, so that it starts from silence when it returns.
                *class = Class::default();
                continue;
            }
            let lowest = music.frequency(pitch);
            let sets = profile.partials.as_chunks::<BANDS>().0.iter().zip(WIDTHS);
            for (bands, (partials, width)) in class.bands.iter_mut().zip(sets) {
                if !partials.iter().any(Partial::is_heard) {
                    *bands = Resonators::default();
                    continue;
                }
                let hertz = array::from_fn(|band| lowest * f64::from(partials[band].ratio));
                let gain = array::from_fn(|band| {
                    let swell =
                        self.swells.gain(index * BANDS + band, profile.motion) * gusts[band];
                    // In the lowest octave, tones a semitone apart beat 12 to 17 times a second. Other
                    // elements play both, so neither of the two is heard here.
                    let clash = if width < 1.0 && band == 0 {
                        above.max(below)
                    } else {
                        0.0
                    };
                    let strength = partials[band].level * swell * presence * (1.0 - clash) * level;
                    strength * filter.gain(hertz[band] as f32)
                });
                let tuning = Tuning::new(hertz, width, &noise);
                let sides = [&mut *out.left, &mut *out.right];
                bands.render(&input[..samples], &tuning, [gain; 2], sides);
            }
        }
    }

    fn is_silent(&self) -> bool {
        self.note.is_silent()
    }
}

#[cfg(test)]
mod tests {
    use super::Profile;
    use crate::{
        audio::SAMPLE_RATE,
        harmony::{Chord, PitchClass},
        instruments::{InstrumentId, testing::Player},
        test_sound::{Recording, spectrum},
    };

    /// Power of a sound from one frequency to another.
    fn power(heard: &Recording, low: f64, high: f64) -> f64 {
        const LENGTH: usize = 1 << 14;
        let bin = |hertz: f64| (hertz * LENGTH as f64 / f64::from(SAMPLE_RATE)) as usize;
        let parts = heard.left.as_chunks::<LENGTH>().0.iter();
        parts
            .map(|part| spectrum(part)[bin(low)..bin(high)].iter().sum::<f64>())
            .sum()
    }

    /// A long stretch of an instrument that has reached its level.
    fn stretch(id: InstrumentId, change: impl Fn(&mut Profile)) -> Recording {
        let mut player = Player::new(id);
        change(&mut player.profile);
        player.press(60);
        player.play(15.0);
        player.play(120.0)
    }

    /// Mean amplitude of the bands of some notes, given as semitones above A in several octaves.
    fn level(heard: &Recording, semitones: &[u8]) -> f32 {
        let hertz = semitones
            .iter()
            .flat_map(|&semitone| [440.0, 880.0].map(|a| a * (f64::from(semitone) / 12.0).exp2()));
        // A few points in each band, because noise is uneven.
        let points =
            hertz.flat_map(|hertz| (-6..=6).map(move |step| hertz + f64::from(step) * 0.2));
        points.map(|hertz| heard.amplitude(hertz)).sum::<f32>() / semitones.len() as f32
    }

    #[test]
    fn follows_the_chord_without_sliding() {
        // D with its fifth, A, then E with its fifth, B.
        let (first, second, between) = ([5, 0], [7, 2], [6, 1]);
        let mut player = Player::new(InstrumentId::Glassy);
        player.press(60);
        player.play(12.0);
        let before = player.play(6.0);
        let inside = level(&before, &first);
        assert!(level(&before, &second) < inside * 0.01);

        player.music.harmony.chord = Chord::new(PitchClass::D.up(2), &[7]);
        let during = player.play(1.0);
        assert!(level(&during, &first) > inside * 0.3, "no sudden end");
        let usual = before.steepest();
        assert!(before.then(during).steepest() < usual * 1.5, "no click");
        assert!(
            level(&player.play(6.0), &between) < inside * 0.01,
            "no slide"
        );
        player.play(6.0);
        let after = player.play(6.0);
        assert!(level(&after, &second) > inside * 0.3);
        assert!(level(&after, &first) < inside * 0.03);
    }

    #[test]
    fn neighbouring_notes_do_not_meet_in_the_lowest_octave() {
        // D major with its seventh, C sharp.
        let mut player = Player::new(InstrumentId::Glassy);
        player.music.harmony.chord = Chord::new(PitchClass::D, &[4, 7, 11]);
        player.press(60);
        player.play(12.0);
        let heard = player.play(12.0);
        let level = |hertz: f64| {
            let points = (-6..=6).map(|step| heard.amplitude(hertz + f64::from(step) * 0.1));
            points.sum::<f32>()
        };
        // The F sharp has no neighbour.
        let [seventh, root, third] = [277.2, 293.7, 370.0].map(level);
        assert!(seventh.max(root) < third * 0.03, "{seventh} {root} {third}");
        for higher in [554.4, 587.3] {
            assert!(level(higher) > third * 0.3, "{higher} Hz is heard");
        }
    }

    #[test]
    fn airy_only_hints_at_the_chord() {
        let mut player = Player::new(InstrumentId::Airy);
        player.press(60);
        player.play(12.0);
        let heard = player.play(6.0);
        let inside = level(&heard, &[5, 0]);
        let outside = level(&heard, &[2, 9]);
        let ratio = inside / outside;
        assert!((1.5..6.0).contains(&ratio), "{ratio}");
    }

    #[test]
    fn notes_that_overlap_do_not_play_the_same_noise() {
        use InstrumentId::{Aeolian, Airy, Frost, Glassy, NightAir};
        for ids in [[Glassy, Frost], [Glassy, Aeolian], [Airy, NightAir]] {
            let mut note = 0;
            let [one, other] = ids.map(|id| {
                let mut player = Player::new(id);
                note += 1;
                player.press(note);
                player.play(15.0);
                player.play(120.0)
            });
            let add = |(a, b): (&f32, &f32)| a + b;
            let both = Recording {
                left: one.left.iter().zip(&other.left).map(add).collect(),
                right: one.right.iter().zip(&other.right).map(add).collect(),
            };
            let power = |heard: &Recording| heard.left.iter().map(|s| s * s).sum::<f32>();
            // Next to two sounds that have nothing in common.
            let louder = 10.0 * (power(&both) / (power(&one) + power(&other))).log10();
            println!("{ids:?}: {louder:.2} dB");
            assert!(louder.abs() < 0.5, "{ids:?}: {louder} dB");
        }
    }

    #[test]
    fn little_is_left_above_two_kilohertz() {
        // Airy hisses there, but with less than this it is hardly air. Frost glares, most of all in
        // the bright scene that it is for.
        for (id, brightness, expected) in [
            (InstrumentId::Airy, 0.5, -27.5..-23.5),
            (InstrumentId::Frost, 0.8, f64::MIN..-24.0),
        ] {
            let heard = stretch(id, |profile| profile.brightness = brightness);
            let share = power(&heard, 2000.0, 20_000.0) / power(&heard, 20.0, 20_000.0);
            let share = 10.0 * share.log10();
            println!("{id:?}: {share:.1} dB");
            assert!(expected.contains(&share), "{id:?}: {share} dB");
        }
    }

    #[test]
    fn night_air_shifts_like_slow_wind_and_stays_behind_the_others() {
        /// Seconds of the parts that are compared.
        const PART: usize = 6;
        // How much stronger the lower octaves are than the upper ones, in decibels.
        let colors = |heard: &Recording| -> Vec<f64> {
            let parts = (0..120 / PART).map(|part| {
                let start = (part * PART) as f32;
                let part = heard.between(start, start + PART as f32);
                10.0 * (power(&part, 100.0, 430.0) / power(&part, 430.0, 1700.0)).log10()
            });
            parts.collect()
        };
        let range = |colors: &[f64]| {
            let mut sorted = colors.to_vec();
            sorted.sort_by(f64::total_cmp);
            sorted[sorted.len() * 9 / 10] - sorted[sorted.len() / 10]
        };
        let night_air = stretch(InstrumentId::NightAir, |_| ());
        let shifting = colors(&night_air);
        let still = colors(&stretch(InstrumentId::NightAir, |profile| {
            profile.gusts = 0.0;
        }));
        let steps = shifting.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        let fastest = steps.fold(0.0, f64::max) / PART as f64;
        let airy = stretch(InstrumentId::Airy, |_| ());
        let [shift, chance] = [&shifting, &still].map(|colors| range(colors));
        let quieter = airy.loudness() - night_air.loudness();
        println!(
            "{shift:.1} dB, {chance:.1} without gusts, up to {fastest:.2} dB per second, \
             {quieter:.1} dB below Airy"
        );
        assert!(shift > chance * 1.5, "{shift} {chance}");
        assert!(fastest < 2.0, "{fastest}");
        assert!(quieter > 0.5, "{quieter}");
    }
}
