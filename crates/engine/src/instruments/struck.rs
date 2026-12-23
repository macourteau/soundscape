//! Struck and plucked sounds: bells, and strings that ring on.
//!
//! A strike starts a handful of partials that ring on by themselves, each fading at its own rate.
//! The longest ones are close pairs of tones, which gives the slow beating of a real bell. The
//! strike settles everything about the note, so nothing that rings ever glides, and its release
//! changes nothing.

use std::{array, f64::consts::TAU};

use serde::{Deserialize, Serialize};

use super::{Instrument, PARTIALS, Partial, Profile};
use crate::{
    audio::{SAMPLE_RATE, StereoMut, flush},
    event::{Note, NoteId},
    harmony::{Pitch, PitchClass},
    music::Music,
};

/// Notes that may ring at full level together. One more fades out the quietest.
const RINGING: usize = 8;

/// Voices beyond [`RINGING`] for those that are fading. Only more strikes than this within
/// [`FADE`] would cut one off.
const FADING: usize = 4;

/// Seconds in which a voice fades when there are too many: long enough not to click.
const FADE: f32 = 0.1;

/// How many of the profile's partials a voice can play: the first ones.
const PLAYED: usize = 8;

/// How many of them, again the first ones, have a companion tone to beat with.
const PAIRS: usize = 4;

/// The tones of a voice: one for each partial, then the companions.
const TONES: usize = PLAYED + PAIRS;

/// Distance of each companion as a multiple of the profile's detune. All are different, so that
/// the partials do not sway together.
const SPREAD: [f32; PAIRS] = [0.7, 0.95, 1.25, 1.5];

/// Strength of a companion next to its partial, for beating of about 2.5 dB.
const COMPANION: f32 = 0.15;

/// The damping of partials is meant for a note at this frequency. Higher ones fade faster.
const REFERENCE: f32 = 440.0;

/// Partials at whole multiples of the note, below it, or above this multiple keep their ratio. The
/// others are strong enough to clash, so they move to the nearest note of the harmony.
const TUNED_BELOW: f32 = 5.0;

/// Partials above this frequency are left out, well before they could fold back.
const HIGHEST: f64 = 16_000.0;

/// Energy of a voice 100 dB below full scale.
const SILENT: f32 = 1e-10;

/// A profile's partials from their ratio, level and damping.
pub(super) const fn ringing(list: &[(f32, f32, f32)]) -> [Partial; PARTIALS] {
    let mut partials = [Partial::NONE; PARTIALS];
    let mut index = 0;
    while index < list.len() {
        let (ratio, level, damping) = list[index];
        partials[index] = Partial {
            ratio,
            level,
            damping,
        };
        index += 1;
    }
    partials
}

/// The instrument.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Struck {
    voices: Box<[Voice; RINGING + FADING]>,
}

/// One ringing note.
///
/// Each tone is a point that turns around the origin and closes in on it. Single precision is
/// enough: it shifts a tone by less than a thousandth of a hertz.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Voice {
    x: [f32; TONES],
    y: [f32; TONES],
    /// One sample's turn and decay.
    turn_x: [f32; TONES],
    turn_y: [f32; TONES],
    /// Position in the attack, from 0 to 1, or in the fade back to 0.
    rise: f32,
    /// Change of `rise` per sample. Negative while the voice makes room for another.
    slope: f32,
    left: f32,
    right: f32,
}

impl Instrument for Struck {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        let ringing = self.voices.iter_mut().filter(|voice| voice.is_ringing());
        if ringing.count() >= RINGING {
            let ringing = self.voices.iter_mut().filter(|voice| voice.is_ringing());
            if let Some(voice) = quietest(ringing) {
                voice.slope = -1.0 / (FADE * SAMPLE_RATE as f32);
            }
        }
        if let Some(voice) = quietest(self.voices.iter_mut()) {
            *voice = Voice::strike(note, profile, music);
        }
    }

    fn note_off(&mut self, _id: NoteId) {}

    fn render(&mut self, _profile: &Profile, _music: &Music, mut out: StereoMut<'_>) {
        for voice in &mut *self.voices {
            if !voice.is_silent() {
                voice.render(&mut out);
            }
        }
    }

    fn is_silent(&self) -> bool {
        self.voices.iter().all(Voice::is_silent)
    }
}

fn quietest<'a>(voices: impl Iterator<Item = &'a mut Voice>) -> Option<&'a mut Voice> {
    voices.min_by(|a, b| a.energy().total_cmp(&b.energy()))
}

impl Voice {
    fn strike(note: Note, profile: &Profile, music: &Music) -> Self {
        let mut voice = Self {
            slope: 1.0 / (profile.attack * SAMPLE_RATE as f32).max(1.0),
            ..Self::default()
        };
        (voice.left, voice.right) = place(note.pitch, profile.width);

        let main = music.frequency(note.pitch) as f32;
        let strength = note.velocity.gain();
        // Brightness spans two octaves, and a softer strike is darker, as with a real mallet.
        let cutoff = profile.cutoff * (2.0 * profile.brightness - 1.0).exp2() * strength.sqrt();
        let excitation = |hertz: f32| 1.0 / (1.0 + (hertz / cutoff).powi(4)).sqrt();
        let level = profile.level * strength;
        let haste = (main / REFERENCE).powf(0.6).max(0.7);

        let mut ratios = [0.0; PLAYED];
        for (index, partial) in profile.partials[..PLAYED].iter().enumerate() {
            let damping = partial.damping * haste;
            ratios[index] = settled_ratio(partial, damping, &ratios[..index], note.pitch, music);
            let frequency = music.frequency(note.pitch) * ratios[index];
            if partial.level <= 0.0 || frequency > HIGHEST {
                continue;
            }
            // Measured against the note itself, so that neither high nor dark notes are quieter.
            let excited = (excitation(frequency as f32) / excitation(main)).min(1.0);
            let level = level * partial.level * excited;
            let decay = (-f64::from(damping) / f64::from(SAMPLE_RATE)).exp();
            let mut start = |tone: usize, frequency: f64, level: f32| {
                let angle = frequency / f64::from(SAMPLE_RATE) * TAU;
                voice.x[tone] = level;
                voice.turn_x[tone] = (angle.cos() * decay) as f32;
                voice.turn_y[tone] = (angle.sin() * decay) as f32;
            };
            start(index, frequency, level);
            if let Some(spread) = SPREAD.get(index) {
                let companion = frequency + f64::from(profile.detune * spread);
                start(PLAYED + index, companion, level * COMPANION);
            }
        }
        voice
    }

    fn render(&mut self, out: &mut StereoMut<'_>) {
        let Self {
            mut x,
            mut y,
            turn_x,
            turn_y,
            mut rise,
            slope,
            left: left_gain,
            right: right_gain,
        } = *self;
        let mut level = 1.0;
        for (left, right) in out.left.iter_mut().zip(out.right.iter_mut()) {
            for tone in 0..TONES {
                let turned = x[tone] * turn_x[tone] - y[tone] * turn_y[tone];
                y[tone] = x[tone] * turn_y[tone] + y[tone] * turn_x[tone];
                x[tone] = turned;
            }
            if rise < 1.0 || slope < 0.0 {
                rise = (rise + slope).clamp(0.0, 1.0);
                level = rise * rise * (3.0 - 2.0 * rise);
            }
            // The companions are a quarter turn apart in the two ears, so that each ear hears the
            // beating at another moment.
            let main = sum(&y[..PLAYED]);
            *left += (main + sum(&y[PLAYED..])) * level * left_gain;
            *right += (main + sum(&x[PLAYED..])) * level * right_gain;
        }
        // High partials fade long before low ones and must not end in denormal numbers.
        self.x = x.map(flush);
        self.y = y.map(flush);
        self.rise = rise;
        if self.is_silent() || rise <= 0.0 {
            *self = Self::default();
        }
    }

    /// How strongly the note rings, without its attack or fade: a new note counts in full.
    fn energy(&self) -> f32 {
        let tones = self.x.iter().chain(&self.y);
        tones.map(|value| value * value).sum()
    }

    fn is_silent(&self) -> bool {
        self.energy() < SILENT
    }

    fn is_ringing(&self) -> bool {
        self.slope >= 0.0 && !self.is_silent()
    }
}

/// The ratio that a partial has in a note struck now. `others` are those of the partials before it.
///
/// It never changes afterwards, so a partial that rings into the next chord has to suit both.
fn settled_ratio(
    partial: &Partial,
    damping: f32,
    others: &[f64],
    note: Pitch,
    music: &Music,
) -> f64 {
    let ratio = f64::from(partial.ratio);
    if partial.ratio < 1.0 || partial.ratio > TUNED_BELOW || ratio.fract() == 0.0 {
        return ratio;
    }
    // By then it has faded by 30 dB and no longer clashes.
    let faded = music.time + (3.45 / damping * SAMPLE_RATE as f32) as u64;
    let harmony = &music.harmony;
    let fits = |class: PitchClass| {
        let now = harmony.chord.tones.contains(class);
        let next = faded <= harmony.chord_ends || harmony.next.tones.contains(class);
        class == note.class() || now && next
    };
    let semitones = |a: f64, b: f64| ((a / b).log2() * 12.0).abs();
    // Two partials closer than a minor third sound rough together, and almost equal ones tremble.
    let smooth = |candidate: f64| {
        let mut distances = others.iter().map(|&other| semitones(candidate, other));
        distances.all(|distance| !(0.001..2.9).contains(&distance))
    };
    let fundamental = music.frequency(note);
    (note.0..=127)
        .map(Pitch)
        .filter(|pitch| fits(pitch.class()))
        .map(|pitch| music.frequency(pitch) / fundamental)
        .filter(|&candidate| smooth(candidate))
        .min_by(|&a, &b| semitones(a, ratio).total_cmp(&semitones(b, ratio)))
        .unwrap_or(1.0)
}

/// Left and right gain of a note. Like bells on a stand, each note name has its own place, and
/// neighbours are far apart. At full width the outermost ones are at the sides.
fn place(pitch: Pitch, width: f32) -> (f32, f32) {
    let place = f32::from(pitch.0 % 12 * 5 % 12) / 5.5 - 1.0;
    ((1.0 - place * width).sqrt(), (1.0 + place * width).sqrt())
}

/// Adds in an order that the compiler can do four at a time.
fn sum(values: &[f32]) -> f32 {
    let (fours, _) = values.as_chunks::<4>();
    let lanes = fours.iter().fold([0.0; 4], |lanes: [f32; 4], four| {
        array::from_fn(|lane| lanes[lane] + four[lane])
    });
    lanes[0] + lanes[1] + (lanes[2] + lanes[3])
}

#[cfg(test)]
mod tests {
    use super::{super::InstrumentId, *};
    use crate::{
        audio::{BLOCK, StereoBlock},
        harmony::Chord,
        instruments::{
            AnyInstrument,
            listen::{Heard, Player},
        },
        time::SampleTime,
    };

    const ALL: [InstrumentId; 3] = [
        InstrumentId::SmallGlass,
        InstrumentId::Bronze,
        InstrumentId::SoftPluck,
    ];

    const D4: u8 = 62;

    fn chord(intervals: &[u8]) -> Chord {
        Chord::new(PitchClass::D, intervals)
    }

    /// A player in a harmony that lasts, with a chord on D.
    fn player(id: InstrumentId, intervals: &[u8]) -> Player {
        let mut player = Player::new(id);
        player.music.harmony.chord = chord(intervals);
        player.music.harmony.next = chord(intervals);
        player.music.harmony.chord_ends = SampleTime(u64::MAX);
        player
    }

    fn hertz(pitch: u8) -> f64 {
        Music::default().frequency(Pitch(pitch))
    }

    fn decibels(ratio: f64) -> f64 {
        20.0 * ratio.log10()
    }

    /// Seconds in which one frequency would fade by 60 dB, from two stretches of a recording.
    fn ring(player: &mut Player, hertz: f64) -> f64 {
        let first = player.listen(0.5).strength(hertz);
        let second = player.listen(0.5).strength(hertz);
        60.0 * 0.5 / decibels(first / second)
    }

    #[test]
    fn strike_plays_its_note_and_rings_until_it_is_silent() {
        for id in ALL {
            let mut player = player(id, &[3, 7]);
            assert!(player.is_silent());
            player.start(1, D4, 100);
            let heard = player.listen(1.0);
            let main = heard.strength(hertz(D4));
            assert!(main > 0.03, "{id:?}: {main}");
            assert!(main > 10.0 * heard.strength(hertz(D4) * 1.1), "{id:?}");
            assert!(!player.is_silent());
            player.listen(45.0);
            assert!(player.is_silent(), "{id:?}");
            assert!(player.listen(0.1).peak() <= 0.0);
        }
    }

    #[test]
    fn release_changes_nothing() {
        let play = |release: bool| {
            let mut player = player(InstrumentId::Bronze, &[3, 7]);
            player.start(1, D4, 100);
            player.listen(0.5);
            if release {
                player.release(1);
            }
            player.listen(1.0)
        };
        assert_eq!(play(true), play(false));
    }

    #[test]
    fn high_notes_and_high_partials_ring_shorter() {
        let ring = |pitch: u8, ratio: f64| {
            let mut player = player(InstrumentId::SoftPluck, &[3, 7]);
            player.profile.detune = 0.0;
            player.start(1, pitch, 100);
            player.listen(0.1);
            ring(&mut player, hertz(pitch) * ratio)
        };
        let low = ring(69, 1.0);
        assert!((low - 6.91 / 2.0).abs() < 0.3, "{low}");
        let octave_up = ring(81, 1.0);
        assert!((0.6..0.7).contains(&(octave_up / low)), "{octave_up}");
        let harmonic = ring(69, 2.0);
        assert!((0.5..0.6).contains(&(harmonic / low)), "{harmonic}");
    }

    #[test]
    fn attack_is_soft_and_clear_of_alert_sounds() {
        for id in ALL {
            for pitch in [60, 72, 84] {
                let mut player = player(id, &[3, 7, 10]);
                player.start(1, pitch, 100);
                let mut onset = player.listen(0.1);
                let share = onset.share(2000.0, 4000.0);
                assert!(share < -16.0, "{id:?} at {pitch}: {share} dB");
                let peak = onset.peak();
                let rest = player.listen(0.1).peak();
                assert!(peak < rest * 1.4, "{id:?} at {pitch}: a spike");
                onset.left.truncate(96);
                onset.right.truncate(96);
                assert!(onset.peak() < peak * 0.1, "{id:?} at {pitch}");
            }
        }
    }

    #[test]
    fn harmony_decides_the_third_of_a_bell() {
        let thirds = |now: &[u8], next: &[u8], seconds_left: u64| {
            let mut player = player(InstrumentId::Bronze, now);
            player.music.harmony.next = chord(next);
            player.music.harmony.chord_ends = SampleTime(seconds_left * u64::from(SAMPLE_RATE));
            player.start(1, D4, 100);
            let heard = player.listen(1.0);
            [3, 4, 5].map(|third| heard.strength(hertz(D4 + third)) > 0.005)
        };
        let (minor, major): (&[u8], &[u8]) = (&[3, 7], &[4, 7]);
        assert_eq!(thirds(minor, minor, 0), [true, false, false]);
        assert_eq!(thirds(major, major, 0), [false, true, false]);
        assert_eq!(thirds(&[5, 7], &[5, 7], 0), [false, false, true]);
        assert_eq!(thirds(major, minor, 60), [false, true, false]);
        assert_eq!(thirds(major, minor, 2), [false, false, false]);
    }

    #[test]
    fn partials_never_clash_or_tremble() {
        let chords: [&[u8]; 6] = [&[], &[3, 7], &[4, 7, 11], &[2, 7], &[5, 7, 10], &[3, 6, 9]];
        for id in ALL {
            let partials = &id.definition().profile.partials[..PLAYED];
            for (tones, pitch) in chords.iter().flat_map(|c| (48..96).map(move |p| (c, p))) {
                let music = player(id, tones).music;
                let mut ratios = Vec::new();
                for partial in partials.iter().take_while(|partial| partial.level > 0.0) {
                    let damping = partial.damping;
                    let ratio = settled_ratio(partial, damping, &ratios, Pitch(pitch), &music);
                    ratios.push(ratio);
                }
                for (index, a) in ratios.iter().enumerate() {
                    for b in &ratios[..index] {
                        let distance = (hertz(pitch) * (a - b)).abs();
                        let fused = distance < 1e-6;
                        assert!(
                            fused || distance > 15.0,
                            "{id:?} {tones:?} {pitch}: {a} {b}"
                        );
                    }
                }
            }
            let sway = id.definition().profile.detune * SPREAD[PAIRS - 1];
            assert!(sway < 1.0, "{id:?}: {sway} Hz");
        }
    }

    #[test]
    fn ringing_note_sways_a_little_and_not_in_both_ears_at_once() {
        let mut player = player(InstrumentId::SoftPluck, &[3, 7]);
        player.profile.partials = ringing(&[(1.0, 1.0, 0.0)]);
        player.profile.detune = 0.5 / SPREAD[0];
        player.start(1, D4, 100);
        player.listen(0.5);
        let parts: Vec<_> = (0..20).map(|_| player.listen(0.1)).collect();
        let sway = |side: fn(&Heard) -> f64| {
            let levels: Vec<_> = parts.iter().map(side).collect();
            let loudest = (0..20).max_by(|&a, &b| levels[a].total_cmp(&levels[b]));
            let quietest = levels.iter().copied().fold(f64::MAX, f64::min);
            let loudest = loudest.expect("there are levels");
            (loudest, decibels(levels[loudest] / quietest))
        };
        let (left, left_depth) = sway(|heard| heard.strength(hertz(D4)));
        let (right, right_depth) = sway(|heard| heard.strength_right(hertz(D4)));
        assert!((1.5..3.0).contains(&left_depth), "{left_depth} dB");
        assert!((1.5..3.0).contains(&right_depth), "{right_depth} dB");
        // A sway lasts 20 parts, and a quarter of it 5.
        let apart = left.abs_diff(right);
        assert!(
            (4..=6).contains(&apart) || (14..=16).contains(&apart),
            "{apart}"
        );
    }

    #[test]
    fn note_names_have_their_own_places_within_the_width() {
        let mut positions: Vec<_> = (60..72)
            .map(|pitch| {
                let (left, right) = place(Pitch(pitch), 0.4);
                assert!(
                    (left * left + right * right - 2.0).abs() < 1e-5,
                    "even power"
                );
                assert_eq!((left, right), place(Pitch(pitch + 12), 0.4));
                (right * right - left * left) / 2.0
            })
            .collect();
        for neighbours in positions.windows(2) {
            assert!(
                (neighbours[0] - neighbours[1]).abs() > 0.25,
                "{positions:?}"
            );
        }
        positions.sort_by(f32::total_cmp);
        assert!((positions[0] + 0.4).abs() < 1e-5 && (positions[11] - 0.4).abs() < 1e-5);
        assert!(
            positions.windows(2).all(|w| w[1] - w[0] > 0.05),
            "{positions:?}"
        );

        // The outermost places.
        for pitch in [60, 67] {
            let mut player = player(InstrumentId::SmallGlass, &[3, 7]);
            player.start(1, pitch, 100);
            let heard = player.listen(0.5);
            let balance = heard.strength_right(hertz(pitch)) / heard.strength(hertz(pitch));
            let (left, right) = place(Pitch(pitch), 0.4);
            let error = balance / f64::from(right / left) - 1.0;
            assert!(error.abs() < 0.2, "{pitch}: {balance}");
        }
    }

    #[test]
    fn deep_and_high_partials_keep_their_ratio() {
        let heard = |id, ratio: f64| {
            let mut player = player(id, &[4, 7]);
            player.profile.brightness = 1.0;
            player.start(1, D4, 100);
            player.listen(0.5).strength(hertz(D4) * ratio)
        };
        assert!(heard(InstrumentId::Bronze, 0.5) > 0.03);
        assert!(heard(InstrumentId::SmallGlass, f64::from(6.63_f32)) > 0.003);
        assert!(heard(InstrumentId::SoftPluck, 3.0) > 0.01);
    }

    #[test]
    fn partials_too_high_to_play_are_left_out() {
        let mut player = player(InstrumentId::SmallGlass, &[3, 7]);
        player.profile.cutoff = 20_000.0;
        player.start(1, 110, 100);
        let folded = 48_000.0 - hertz(110) * f64::from(6.63_f32);
        assert!(player.listen(0.5).strength(folded) < 1e-5);
    }

    #[test]
    fn brightness_and_pitch_hardly_change_the_level() {
        let strength = |id, pitch: u8, brightness: f32| {
            let mut player = player(id, &[3, 7]);
            player.profile.brightness = brightness;
            player.start(1, pitch, 100);
            player.listen(0.3).peak()
        };
        for id in ALL {
            let medium = strength(id, 72, 0.5);
            for (pitch, brightness) in [(72, 0.0), (72, 1.0), (60, 0.5), (84, 0.5)] {
                let change = decibels(f64::from(strength(id, pitch, brightness) / medium));
                assert!(
                    change.abs() < 4.0,
                    "{id:?} {pitch} {brightness}: {change} dB"
                );
            }
        }
    }

    #[test]
    fn brightness_and_strength_open_the_sound() {
        let upper = |brightness: f32, velocity: u8| {
            let mut player = player(InstrumentId::SmallGlass, &[3, 7]);
            player.profile.brightness = brightness;
            player.start(1, 74, velocity);
            let heard = player.listen(0.5);
            heard.strength(hertz(98)) / heard.strength(hertz(74))
        };
        let medium = upper(0.5, 100);
        assert!(upper(0.0, 100) < medium * 0.6);
        assert!(upper(1.0, 100) > medium * 1.5);
        assert!(upper(0.5, 30) < medium * 0.8);
    }

    #[test]
    fn extra_notes_fade_out_the_quietest_without_a_click() {
        let mut player = player(InstrumentId::SmallGlass, &[]);
        // The first two are far weaker than the rest.
        for (index, pitch) in [60, 65, 71, 73, 75, 77, 79, 81].into_iter().enumerate() {
            player.start(index as u32, pitch, if index < 2 { 20 } else { 100 });
            player.listen(0.2);
        }
        let mut undisturbed = player.clone();
        undisturbed.listen(0.3);
        let expected = undisturbed.listen(0.3);
        for pitch in [60, 65] {
            assert!(expected.strength(hertz(pitch)) > 0.001, "{pitch}");
        }

        let before = player.clone().listen(0.3);
        player.start(8, 49, 60);
        player.start(9, 56, 60);
        let during = player.listen(0.3);
        assert!(during.sharpest_bend() < before.sharpest_bend() * 1.1);
        let after = player.listen(0.3);
        for pitch in [60, 65] {
            assert!(after.strength(hertz(pitch)) < 1e-4, "{pitch}");
        }
        for pitch in [71, 73, 75, 77, 79, 81] {
            let kept = after.strength(hertz(pitch)) / expected.strength(hertz(pitch));
            assert!((0.99..1.01).contains(&kept), "{pitch}: {kept}");
        }
    }

    #[test]
    fn many_quick_strikes_do_not_click_or_pile_up() {
        let mut player = player(InstrumentId::Bronze, &[3, 7]);
        let mut heard = Heard::default();
        for index in 0..60 {
            player.start(index, 60 + (index * 7 % 12) as u8, 100);
            let part = player.listen(0.03);
            heard.left.extend(part.left);
            heard.right.extend(part.right);
        }
        assert!(heard.peak() < 2.5, "{}", heard.peak());
        let mut single = Player::new(InstrumentId::Bronze);
        single.start(1, 71, 100);
        let bend = single.listen(0.5).sharpest_bend();
        assert!(heard.sharpest_bend() < bend * 8.0);

        player.listen(0.2);
        let AnyInstrument::Struck(struck) = &player.instrument else {
            panic!("bells are struck");
        };
        let sounding = struck.voices.iter().filter(|voice| !voice.is_silent());
        assert_eq!(sounding.count(), RINGING, "faded voices are free again");
    }

    #[test]
    fn restored_instrument_continues_exactly_and_is_small() {
        let mut original = player(InstrumentId::SmallGlass, &[3, 7]);
        for index in 0..12 {
            original.start(index, 60 + index as u8, 100);
        }
        original.listen(0.05);
        let expected = original.clone().listen(1.0);
        original.restore();
        assert_eq!(original.listen(1.0), expected);
        assert!(original.state_size() < 3000, "{}", original.state_size());
    }

    #[test]
    fn extreme_notes_and_settings_stay_in_bounds() {
        for (pitch, velocity, brightness) in [(0, 127, 1.0), (127, 127, 1.0), (127, 1, 0.0)] {
            for id in ALL {
                let mut player = player(id, &[3, 7]);
                player.profile.brightness = brightness;
                player.start(1, pitch, velocity);
                let peak = player.listen(2.0).peak();
                assert!(peak.is_finite() && peak < 1.5, "{id:?} {pitch}: {peak}");
            }
        }
    }

    #[test]
    fn fading_partials_never_become_denormal() {
        let mut struck = Struck::default();
        let mut player = player(InstrumentId::Bronze, &[3, 7]);
        player.start(1, D4, 100);
        for _ in 0..40 {
            player.listen(1.0);
            if let AnyInstrument::Struck(playing) = &player.instrument {
                struck.clone_from(playing);
            }
            let voices = struck.voices.iter();
            let mut values = voices.flat_map(|voice| voice.x.iter().chain(&voice.y));
            assert!(values.all(|value| !value.is_subnormal()));
        }
    }

    #[test]
    fn allocates_nothing_while_playing() {
        let mut player = player(InstrumentId::SmallGlass, &[3, 7]);
        let mut block = StereoBlock::SILENCE;
        let allocations = allocation_counter::measure(|| {
            for index in 0..20 {
                player.start(index, 60, 100);
                let out = block.slice_mut(0..BLOCK);
                let instrument = player.instrument.get_mut();
                instrument.render(&player.profile, &player.music, out);
                player.release(index);
            }
        });
        assert_eq!(allocations.count_total, 0);
    }
}
