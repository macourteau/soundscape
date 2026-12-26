//! Held sounds made of sines: organs, reeds, pads and basses.
//!
//! Each partial is a pair of tones a fraction of a hertz apart, one in the centre and a weaker one
//! that is opposite on the two sides, so that the partial leans slowly from one side to the other.
//! A pair detuned in hertz sways equally slowly in every register, while detuning a whole waveform
//! would make its upper partials tremble. The filter is a gain for each partial.
//!
//! Voices can differ a little in pitch and filter, and go through a curve one by one. The curve
//! would turn a chord into tones between its notes. Noise around the first partials, the breath of
//! a flute, belongs to the voice as well and goes the same way.

use std::{
    array,
    f32::consts::{LN_2, PI},
};

use serde::{Deserialize, Serialize};

use super::{Instrument, PARTIALS, Partial, Profile, held_note::HeldNote, profile::same_ratio};
use crate::{
    audio::{MOST, SAMPLE_RATE, StereoMut, flush},
    chance::Chance,
    dsp::{
        BANDS, Curve, LANES, LowPasses, Resonators, SinePairs, SlowHighPass, Swells, Tuning,
        WhiteNoise, centre_and_side, width_at,
    },
    event::{Note, NoteId},
    music::Music,
};

/// Enough for a chord of five and the tails of the one before it.
const VOICES: usize = 10;

/// How far the voices are apart at a tolerance of 1, to either side: in cents, but never more than
/// some hertz, and in octaves of the filter.
///
/// All partials of a voice move by the same number of hertz. Two voices on one note then beat less
/// than once a second in every register, while a ratio would make their upper partials tremble.
const CENTS_APART: f32 = 3.0;
const HERTZ_APART: f32 = 0.35;
const OCTAVES_APART: f32 = 0.12;

/// Seconds that a voice takes to wander through its share of that and back, about.
const WANDERING: f32 = 12.0;

/// Width in hertz of the breath around a partial. Narrower bands flutter more.
const BREATH_WIDTH: f32 = 200.0;

/// The first of the [`WhiteNoise`]s that breath is made of. Notes take turns with the 128
/// from here on, so that those that sound together, in whatever element, have a breath of their
/// own.
const FIRST_SOURCE: u8 = 128;

/// The instrument.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Harmonic {
    voices: [Voice; VOICES],
    swells: Swells,
    wandering: Swells,
    high_pass: SlowHighPass,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Voice {
    note: HeldNote,
    /// Frequency of the note.
    hertz: f32,
    /// Share of the filter's sweep that is still ahead.
    sweep: f32,
    groups: [Group; PARTIALS / LANES],
    breath: Breath,
}

/// Some of the partials of a voice.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Group {
    hertz: [f32; LANES],
    /// Strength before the envelope, the filter and the motion.
    level: [f32; LANES],
    damping: [f32; LANES],
    sines: SinePairs,
}

/// Noise around the first partials of a voice.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Breath {
    /// Picks the [`WhiteNoise`].
    source: u8,
    /// Those in the centre, and those that are opposite on the two sides.
    bands: Resonators,
}

impl Instrument for Harmonic {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        let voice = self
            .voices
            .iter_mut()
            .min_by(|a, b| a.note.weight().total_cmp(&b.note.weight()))
            .expect("there is at least one voice");
        voice.start(note, profile, music);
    }

    fn note_off(&mut self, id: NoteId) {
        for voice in &mut self.voices {
            voice.note.release(id);
        }
    }

    fn render(&mut self, profile: &Profile, music: &Music, out: StereoMut<'_>) {
        let (samples, ticks) = (out.left.len(), out.ticks);
        self.swells.advance(profile.motion_time, ticks);
        self.wandering.advance(WANDERING, ticks);
        let tide = profile.tide(music.transport);
        // The level belongs to the loudness of the instrument, not to its tone.
        let curve = (profile.drive > 0.0)
            .then(|| Curve::new(profile.drive / profile.level, profile.offset));
        let mut tones = [[0.0; MOST]; 2];
        for (index, voice) in self.voices.iter_mut().enumerate() {
            if voice.note.is_silent() {
                continue;
            }
            let pulse = pulse(self.swells.gain(VOICES * PARTIALS + index, 1.0), profile);
            let motion = |partial, ratio| {
                self.swells.gain(index * PARTIALS + partial, profile.motion) * pulse(ratio)
            };
            let apart = profile.tolerance * place(index, &self.wandering);
            if let Some(curve) = curve {
                let mut clean = [[0.0; MOST]; 2];
                let own = clean.each_mut().map(|tone| &mut tone[..samples]);
                voice.render(profile, tide, motion, apart, music, ticks, own);
                add_bent(curve, &clean, &mut tones);
            } else {
                let shared = tones.each_mut().map(|tone| &mut tone[..samples]);
                voice.render(profile, tide, motion, apart, music, ticks, shared);
            }
        }
        // Also for a clean sound. If it stopped when a drive fades to nothing, its small shift of
        // phase would end in a click.
        self.high_pass.process(
            music.rate,
            tones.each_mut().map(|tone| &mut tone[..samples]),
        );
        let [centre, side] = tones;
        let tones = centre.into_iter().zip(side);
        for ((left, right), (centre, side)) in out.left.iter_mut().zip(out.right).zip(tones) {
            *left += centre + side;
            *right += centre - side;
        }
    }

    fn is_silent(&self) -> bool {
        self.voices.iter().all(|voice| voice.note.is_silent())
    }
}

/// Where a voice is between the ends of what sets voices apart, from -1 to 1. Half of it is fixed,
/// and half wanders.
fn place(voice: usize, wandering: &Swells) -> f32 {
    /// Spreads any number of voices evenly.
    const GOLDEN: f32 = 0.618_034;
    let own = ((voice as f32 + 1.0) * GOLDEN).fract();
    own + wandering.gain(voice, 1.0) - 1.0
}

/// What turns the partials of a sawtooth, given by their ratios, into those of a pulse wave as far
/// as the narrowing says. `swell`, from 0 to 1, moves its width from an eighth of a cycle to a half.
///
/// Up to the sixteenth partial, none comes and goes twice a second if a swell lasts 13 seconds or
/// more.
fn pulse(swell: f32, profile: &Profile) -> impl Fn(f32) -> f32 {
    let narrowing = profile.narrowing;
    let width = 0.13 + 0.37 * swell;
    // Divided by the first, the first partial is always as strong as that of the sawtooth. Divided
    // by the second, all of them together are.
    let first = (PI * width).sin();
    let all = (3.0 * width * (1.0 - width)).sqrt();
    let level = first + profile.evenness * (all - first);
    move |ratio| {
        if narrowing <= 0.0 {
            return 1.0;
        }
        let of_pulse = (PI * width * ratio).sin().abs() / level;
        // A mix of both waves. If the narrowing set the width instead, a sound that starts to turn
        // into a pulse would lose its even partials at once.
        1.0 + narrowing * (of_pulse - 1.0)
    }
}

/// Keeps breath out of the lowest range, where a band as wide as [`BREATH_WIDTH`] is a rumble.
fn above_rumble(hertz: f32) -> f32 {
    (1.0 + (150.0 / hertz).powi(4)).recip()
}

/// Adds a sound that consists of a centre and a side tone to others, after a curve has bent what is
/// heard on the left and what is heard on the right.
fn add_bent(curve: Curve, clean: &[[f32; MOST]; 2], [centre, side]: &mut [[f32; MOST]; 2]) {
    let clean = clean[0].iter().zip(&clean[1]);
    for ((&same, &opposite), (centre, side)) in clean.zip(centre.iter_mut().zip(side)) {
        let left = curve.at(same + opposite) * 0.5;
        let right = curve.at(same - opposite) * 0.5;
        *centre += left + right;
        *side += left - right;
    }
}

impl Voice {
    fn start(&mut self, note: Note, profile: &Profile, music: &Music) {
        // A voice that still sounds keeps its phases, so that taking it over cannot click.
        let fresh = self.note.is_silent();
        self.note.start(note, profile);
        self.breath.source = FIRST_SOURCE + (note.id.0 % 128) as u8;
        self.sweep = 1.0;
        let chance = Chance::new(note.id.0);
        let random = |partial: usize, purpose| {
            chance.draw(note.element, partial as u64, purpose) as f64 / u64::MAX as f64
        };
        let fundamental = music.frequency(note.pitch);
        self.hertz = fundamental as f32;
        let highest = music.rate.highest_partial();
        for (index, partial) in profile.partials.iter().enumerate() {
            let group = &mut self.groups[index / LANES];
            let lane = index % LANES;
            let hertz = fundamental * f64::from(partial.ratio);
            group.set(lane, partial, hertz as f32, highest);

            // Every pair sways at its own rate, from its own place between the sides.
            let sway = f64::from(profile.detune) * (0.6 + 0.8 * random(index, "sway"));
            let sines = &mut group.sines;
            sines.tune(lane, [hertz - sway / 2.0, hertz + sway / 2.0], music.rate);
            if fresh {
                sines.place(lane, [random(index, "centre"), random(index, "side")]);
            }
        }
    }

    /// Adds the part of the block that lasts for some ticks.
    #[allow(
        clippy::too_many_arguments,
        reason = "a struct for them would be used only here"
    )]
    fn render(
        &mut self,
        profile: &Profile,
        tide: f32,
        motion: impl Fn(usize, f32) -> f32,
        apart: f32,
        music: &Music,
        ticks: usize,
        mut tones: [&mut [f32]; 2],
    ) {
        let seconds = ticks as f32 / SAMPLE_RATE as f32;
        self.sweep = flush(self.sweep * (-4.6 * seconds / profile.sweep_time).exp());
        let filter = profile.filter(profile.sweep * self.sweep + tide + apart * OCTAVES_APART);
        // The first partial keeps its level, so that a darker sound is not a quieter one and high
        // notes are as strong as low ones.
        let makeup = filter.gain(self.groups[0].hertz[0]).recip();
        let envelope = self.note.advance(profile, ticks) * makeup;
        let highest = music.rate.highest_partial();
        for (group, partials) in self.groups.iter_mut().zip(profile.partials.chunks(LANES)) {
            group.follow(partials, self.hertz, highest);
        }
        let cent = self.hertz * LN_2 / 1200.0;
        let shift = apart * (CENTS_APART * cent).min(HERTZ_APART);
        for (index, group) in self.groups.iter_mut().enumerate() {
            let mut gains = [[0.0; LANES]; 2];
            for lane in 0..LANES {
                let hertz = group.hertz[lane];
                let swell = motion(index * LANES + lane, hertz / self.hertz);
                let gain = group.level[lane] * filter.gain(hertz) * swell * envelope;
                let [centre, side] = centre_and_side(width_at(hertz, profile.width));
                gains[0][lane] = gain * centre;
                gains[1][lane] = gain * side;
            }
            if index == 0 && profile.air > 0.0 {
                let hertz = array::from_fn(|band| group.hertz[band]);
                let gains = gains.map(|row| array::from_fn(|band| row[band] * profile.air));
                let tones = tones.each_mut().map(|tone| &mut **tone);
                self.breath.render(music, hertz, gains, tones);
            }
            let tones = tones.each_mut().map(|tone| &mut **tone);
            group.sines.render(gains, shift.into(), music.rate, tones);
            group.fade(seconds);
        }
    }
}

impl Breath {
    /// Adds noise around partials at some frequencies, each as loud as a sine with the same gain.
    fn render(
        &mut self,
        music: &Music,
        hertz: [f32; BANDS],
        gains: [[f32; BANDS]; 2],
        tones: [&mut [f32]; 2],
    ) {
        /// The root of 3 / 2, because a sine has a power of 1 / 2 and the noise one of 1 / 3.
        const AS_LOUD: f32 = 1.224_745;
        let samples = tones[0].len();
        let mut noise = [[0.0; 2]; MOST];
        // Far from its middle, a band falls like two low-passes.
        let skirts = LowPasses {
            stages: 2,
            corner: BREATH_WIDTH,
        };
        let mut white = WhiteNoise::new(self.source, music.transport.time(), music.rate, skirts);
        for noise in &mut noise[..samples] {
            *noise = white.draw();
        }
        let shares = hertz.map(|hertz| AS_LOUD * above_rumble(hertz));
        let gains = gains.map(|row| array::from_fn(|band| row[band] * shares[band]));
        let tuning = Tuning::new(hertz.map(f64::from), BREATH_WIDTH, &white);
        self.bands.render(&noise[..samples], &tuning, gains, tones);
    }
}

impl Group {
    fn set(&mut self, lane: usize, partial: &Partial, hertz: f32, highest: f32) {
        self.hertz[lane] = hertz;
        self.level[lane] = if hertz < highest { partial.level } else { 0.0 };
        self.damping[lane] = partial.damping;
    }

    /// Takes the present levels from the profile, whose partials belong to a note at `own` hertz.
    /// One that has given way to another is silent, and one that fades by itself goes its own way.
    fn follow(&mut self, partials: &[Partial], own: f32, highest: f32) {
        for (lane, partial) in partials.iter().enumerate() {
            let hertz = self.hertz[lane];
            if self.damping[lane] <= 0.0 {
                let stays = hertz < highest && same_ratio(hertz / own, partial.ratio);
                self.level[lane] = if stays { partial.level } else { 0.0 };
            }
        }
    }

    /// Weakens the partials that fade by themselves.
    fn fade(&mut self, seconds: f32) {
        for (level, damping) in self.level.iter_mut().zip(self.damping) {
            if damping > 0.0 {
                *level = flush(*level * (-damping * seconds).exp());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        instruments::{InstrumentId, harmonics, profile::sawtooth, testing::Player},
        test_sound::{Recording, level_at},
    };

    /// A plain player of this method, with only the changes given.
    fn player(profile: &Profile) -> Player {
        let mut player = Player::new(InstrumentId::SlowOrgan);
        player.profile = *profile;
        player
    }

    #[test]
    fn plays_the_partials_of_the_profile_at_their_pitch() {
        let mut player = player(&Profile {
            partials: harmonics(&[1.0, 0.0, 0.5]),
            ..Profile::PLAIN
        });
        player.press(69);
        player.play(0.5);
        let heard = player.play(1.0);
        let strength = 100.0 / 127.0;
        for (hertz, level) in [(440.0, 1.0), (880.0, 0.0), (1320.0, 0.5), (441.0, 0.5)] {
            // The Hann window shows half of a tone that is one cycle off.
            let level = level * strength;
            let amplitude = heard.amplitude(hertz);
            assert!((amplitude - level).abs() < 0.03, "{hertz}: {amplitude}");
        }
    }

    #[test]
    fn sounding_note_follows_the_levels_and_keeps_its_pitches() {
        let mut player = player(&Profile {
            partials: harmonics(&[1.0, 0.5, 0.5]),
            sustain: 0.5,
            ..Profile::PLAIN
        });
        player.press(69);
        player.play(2.0);
        let before = player.play(1.0).amplitude(440.0);
        player.profile.partials = harmonics(&[1.0, 0.25, 0.0, 0.5]);
        // Another partial in the same place belongs to the next note.
        player.profile.partials[2] = Partial::steady(3.5, 0.5);
        player.profile.sustain = 1.0;
        player.profile.level = 0.75;
        player.play(1.0);
        let after = player.play(1.0);
        for (ratio, level) in [
            (1.0, 1.5),
            (2.0, 0.375),
            (3.0, 0.0),
            (3.5, 0.0),
            (4.0, 0.75),
        ] {
            let heard = after.amplitude(440.0 * ratio) / before;
            assert!((heard - level).abs() < 0.01, "{ratio}: {heard}");
        }
    }

    #[test]
    fn brightness_opens_the_filter_of_a_sounding_note() {
        let mut player = player(&Profile {
            partials: harmonics(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
            cutoff: 800.0,
            ..Profile::PLAIN
        });
        player.press(57);
        let levels = [0.0, 0.5, 1.0].map(|brightness| {
            player.profile.brightness = brightness;
            player.play(0.5);
            let heard = player.play(1.0);
            [220.0, 1760.0].map(|hertz| heard.amplitude(hertz))
        });
        assert!(levels[1][1] > levels[0][1] * 3.0, "{levels:?}");
        assert!(levels[2][1] > levels[1][1] * 3.0, "{levels:?}");
        assert!((levels[2][0] / levels[0][0] - 1.0).abs() < 0.01);
    }

    #[test]
    fn sweep_closes_the_filter_and_damping_removes_partials() {
        let upper = |profile| {
            let mut player = player(&Profile {
                partials: harmonics(&[1.0, 1.0]),
                cutoff: 300.0,
                ..profile
            });
            player.press(69);
            let heard = player.play(3.0);
            [0.1, 2.5].map(|start| heard.between(start, start + 0.2).amplitude(880.0))
        };
        let [early, late] = upper(Profile {
            sweep: 2.0,
            sweep_time: 1.0,
            ..Profile::PLAIN
        });
        assert!(early > late * 1.5, "sweep: {early} {late}");
        let mut damped = harmonics(&[1.0, 1.0]);
        damped[1].damping = 2.0;
        let mut player = player(&Profile {
            partials: damped,
            ..Profile::PLAIN
        });
        player.press(69);
        let heard = player.play(2.2);
        let level = |start, hertz| heard.between(start, start + 0.2).amplitude(hertz);
        let fall = level(1.9, 880.0) / level(0.9, 880.0);
        assert!((fall - (-2.0_f32).exp()).abs() < 0.02, "damping: {fall}");
        assert!((level(1.9, 440.0) / level(0.9, 440.0) - 1.0).abs() < 0.01);
    }

    #[test]
    fn taking_over_a_voice_does_not_click() {
        let mut player = player(&Profile::PLAIN);
        for pitch in 40..40 + VOICES as u8 {
            player.press(pitch);
        }
        player.play(1.0);
        let before = player.play(0.5);
        let usual = before.steepest();
        player.press(50);
        let across = before.then(player.play(0.05)).steepest();
        assert!(across < usual * 1.3, "{usual} {across}");
    }

    #[test]
    fn partials_too_high_for_the_sample_rate_are_left_out() {
        let mut player = player(&Profile {
            partials: harmonics(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
            ..Profile::PLAIN
        });
        // The eighth partial of this A lies at 28 kHz and would be heard at 20 kHz.
        player.press(105);
        assert!(player.play(1.0).peak() <= 0.0);
    }

    #[test]
    fn new_note_takes_a_released_voice_before_a_held_one() {
        let mut player = player(&Profile {
            release: 5.0,
            ..Profile::PLAIN
        });
        for pitch in 60..60 + VOICES as u8 {
            player.press(pitch);
        }
        player.play(1.0);
        player.release(64);
        player.press(90);
        player.play(0.5);
        let heard = player.play(1.0);
        let hertz = |pitch: f64| 440.0 * ((pitch - 69.0) / 12.0).exp2();
        for held in (60..60 + VOICES as u8).filter(|&pitch| pitch != 64) {
            assert!(heard.amplitude(hertz(held.into())) > 0.7, "{held}");
        }
        assert!(heard.amplitude(hertz(64.0)) < 0.1);
    }

    #[test]
    fn sides_differ_little_in_the_bass_and_more_towards_the_top() {
        /// The first partial at 110 Hz, and the sixteenth.
        const HERTZ: [f64; 2] = [110.0, 1760.0];
        let mut partials = harmonics(&[1.0; PARTIALS]);
        partials[1..PARTIALS - 1].fill(Partial::NONE);
        // Strength of what the sides do not share, against what they do.
        let differences = |width| {
            let mut player = player(&Profile {
                partials,
                width,
                detune: 0.5,
                ..Profile::PLAIN
            });
            player.press(45);
            player.play(1.0);
            let heard = player.play(1.0);
            let mut opposite = heard.clone();
            for right in &mut opposite.right {
                *right = -*right;
            }
            HERTZ.map(|hertz| opposite.mono().amplitude(hertz) / heard.mono().amplitude(hertz))
        };
        assert!(differences(0.0).iter().all(|&difference| difference < 1e-6));
        let [low, high] = differences(1.0);
        assert!((0.1..0.35).contains(&low), "{low}");
        assert!((0.6..1.0).contains(&high), "{high}");
    }

    /// Three seconds of a chord, driven hard into an uneven curve, after a second to settle.
    fn driven(pitches: &[u8], level: f32) -> Recording {
        let mut player = player(&Profile {
            level,
            drive: 1.0,
            offset: 0.3,
            width: 1.0,
            ..Profile::PLAIN
        });
        for &pitch in pitches {
            player.press(pitch);
        }
        player.play(1.0);
        player.play(3.0)
    }

    #[test]
    fn curve_makes_harmonics_but_no_tones_between_the_notes() {
        const A: f64 = 220.0;
        const D: f64 = 293.664_8;
        let heard = driven(&[57, 62], 0.1);
        for side in [&heard.left, &heard.right] {
            let level = |hertz| level_at(side, hertz) - level_at(side, A);
            for harmonic in [2.0 * A, 2.0 * D] {
                assert!(
                    (-24.0..-12.0).contains(&level(harmonic)),
                    "{harmonic}: {}",
                    level(harmonic)
                );
            }
            for between in [D - A, D + A, 2.0 * A - D, 2.0 * D - A] {
                assert!(level(between) < -90.0, "{between}: {}", level(between));
            }
            // The constant that an uneven curve adds is gone.
            let mean = side.iter().sum::<f32>() / side.len() as f32;
            assert!(mean.abs() < 1e-5, "{mean}");
        }
    }

    #[test]
    fn level_does_not_change_what_the_curve_does() {
        let [quiet, loud] = [0.05, 0.5].map(|level| driven(&[57], level));
        for (quiet, loud) in quiet.left.iter().zip(&loud.left) {
            assert!((quiet * 10.0 - loud).abs() < 1e-4);
        }
    }

    #[test]
    fn drive_can_fade_to_nothing_without_a_click() {
        let mut player = player(&Profile {
            drive: 1e-3,
            offset: 0.3,
            ..Profile::PLAIN
        });
        player.press(33);
        player.play(1.0);
        let before = player.play(0.5);
        let usual = before.steepest();
        player.profile.drive = 0.0;
        let across = before.then(player.play(0.1)).steepest();
        assert!(across < usual * 1.1, "{usual} {across}");
    }

    #[test]
    fn tolerance_moves_the_filter_of_a_held_note_a_little() {
        let highest_to_lowest = |tolerance| {
            let mut player = player(&Profile {
                partials: harmonics(&[1.0, 1.0]),
                cutoff: 200.0,
                tolerance,
                ..Profile::PLAIN
            });
            player.press(57);
            player.play(1.0);
            let levels = [0; 40].map(|_| player.play(0.5).amplitude(440.0));
            levels.into_iter().fold(0.0, f32::max) / levels.into_iter().fold(f32::MAX, f32::min)
        };
        let [exact, apart] = [0.0, 1.0].map(highest_to_lowest);
        assert!(exact < 1.01, "{exact}");
        assert!((1.03..1.1).contains(&apart), "{apart}");
    }

    #[test]
    fn tolerance_sets_voices_apart_so_little_that_they_never_tremble() {
        /// Repeats one note, and returns how far the level of a partial moves and how far it
        /// moves in a quarter of a second, as shares of the highest.
        fn movement(tolerance: f32, pitch: u8, partial: f64) -> [f32; 2] {
            let mut player = player(&Profile {
                partials: harmonics(&[1.0, 0.0, 0.0, 1.0]),
                tolerance,
                ..Profile::PLAIN
            });
            player.press(pitch);
            player.press(pitch);
            player.play(1.0);
            let hertz = partial * 440.0 * ((f64::from(pitch) - 69.0) / 12.0).exp2();
            let levels: Vec<_> = (0..80)
                .map(|_| player.play(0.25).amplitude(hertz))
                .collect();
            let highest = levels.iter().copied().fold(0.0, f32::max);
            let lowest = levels.iter().copied().fold(f32::MAX, f32::min);
            let steps = levels.windows(2).map(|pair| (pair[1] - pair[0]).abs());
            [highest - lowest, steps.fold(0.0, f32::max)].map(|change| change / highest)
        }
        for (pitch, partial) in [(45, 1.0), (57, 4.0), (81, 1.0), (81, 4.0)] {
            assert!(movement(0.0, pitch, partial)[0] < 0.01);
            let [far, fast] = movement(1.0, pitch, partial);
            println!("{pitch}, partial {partial}: {far} {fast}");
            // A beat of 0.7 Hz changes by half in a quarter of a second.
            assert!(far > 0.5 && fast < 0.55, "{pitch}, {partial}: {far} {fast}");
        }
    }

    #[test]
    fn breath_is_as_loud_as_what_it_surrounds_but_never_a_rumble() {
        // Power of the breath against that of the tones, in decibels.
        let breath = |pitches: &[u8]| {
            let [tones, both] = [0.0, 1.0].map(|air| {
                let mut player = player(&Profile {
                    air,
                    width: 1.0,
                    detune: 0.5,
                    ..Profile::PLAIN
                });
                for &pitch in pitches {
                    player.press(pitch);
                }
                player.play(1.0);
                player.play(10.0).left
            });
            let power =
                |samples: &mut dyn Iterator<Item = f32>| samples.map(|s| s * s).sum::<f32>();
            let alone = power(&mut both.iter().zip(&tones).map(|(both, tone)| both - tone));
            10.0 * (alone / power(&mut tones.iter().copied())).log10()
        };
        // The bands of these notes overlap. If they shared their noise, it would add up.
        for pitches in [&[69][..], &[69, 71, 72, 74]] {
            let level = breath(pitches);
            assert!(level.abs() < 1.0, "{pitches:?}: {level} dB");
        }
        let low = breath(&[33]);
        assert!(low < -20.0, "{low} dB");
    }

    #[test]
    fn curve_bends_the_breath_together_with_its_note() {
        const DRIVE: f32 = 8.0;
        let mut player = player(&Profile {
            air: 1.0,
            drive: DRIVE,
            ..Profile::PLAIN
        });
        player.press(69);
        // The curve lets nothing through that is louder than this.
        let peak = player.play(2.0).peak() * DRIVE;
        assert!((0.9..1.1).contains(&peak), "{peak}");
    }

    #[test]
    fn narrowing_moves_the_upper_partials_and_sets_in_gently() {
        // Lowest and highest level of a partial while the width of the pulse moves, next to its
        // level in the profile.
        let range = |narrowing, partial: f64| {
            let mut player = player(&Profile {
                partials: harmonics(&[1.0; 3]),
                narrowing,
                motion_time: 10.0,
                ..Profile::PLAIN
            });
            player.press(69);
            player.play(1.0);
            let levels = (0..100).map(|_| player.play(0.2).amplitude(440.0 * partial) * 1.27);
            levels.fold([f32::MAX, 0.0], |[low, high], level| {
                [low.min(level), high.max(level)]
            })
        };
        for partial in [1.0, 2.0, 3.0] {
            let [low, high] = range(1.0, partial);
            if partial > 1.0 {
                assert!(low < 0.1 && high > 1.5, "{partial}: {low} to {high}");
            } else {
                assert!(low > 0.99 && high < 1.01, "{partial}: {low} to {high}");
            }
            // A pulse has no even partials when it is a square. The first step towards it takes
            // little from them.
            let [low, high] = range(0.02, partial);
            assert!(low > 0.97 && high < 1.03, "{partial}: {low} to {high}");
        }
    }

    #[test]
    fn even_narrowing_moves_partials_but_not_the_loudness() {
        /// The level of a partial and the power of the whole.
        fn measure(player: &mut Player, partial: f64) -> [f32; 2] {
            let heard = player.play(0.2);
            let power = heard.left.iter().map(|sample| sample * sample).sum();
            [heard.amplitude(440.0 * partial), power]
        }
        // Lowest and highest of both while the width of the pulse moves, against the sawtooth.
        let ranges = |narrowing, partial| {
            let mut player = player(&Profile {
                partials: harmonics(&sawtooth()),
                evenness: 1.0,
                motion_time: 10.0,
                ..Profile::PLAIN
            });
            player.press(69);
            player.play(1.0);
            let usual = measure(&mut player, partial);
            player.profile.narrowing = narrowing;
            let heard = [0; 100].map(|_| measure(&mut player, partial));
            [0, 1].map(|which| {
                let shares = heard.map(|values| values[which] / usual[which]);
                let low = shares.into_iter().fold(f32::MAX, f32::min);
                [low, shares.into_iter().fold(0.0, f32::max)]
            })
        };
        for partial in [2.0, 3.0] {
            let [[low, high], [quiet, loud]] = ranges(1.0, partial);
            assert!(low < 0.1 && high > 1.3, "{partial}: {low} to {high}");
            // Not quite the same, because the partials above the sixteenth are missing.
            assert!(quiet > 0.95 && loud < 1.05, "{quiet} to {loud}");
            // A pulse has no even partials when it is a square. The first step towards it takes
            // little from them.
            let [[low, high], _] = ranges(0.02, partial);
            assert!(low > 0.97 && high < 1.03, "{partial}: {low} to {high}");
        }
    }
}
