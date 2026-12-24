//! Held sounds made of sines: organs, reeds, pads and basses.
//!
//! Each partial is a pair of tones a fraction of a hertz apart, one in the centre and a weaker one
//! that is opposite on the two sides, so that the partial leans slowly from one side to the other.
//! A pair detuned in hertz sways equally slowly in every register, while detuning a whole waveform
//! would make its upper partials tremble. The filter is a gain for each partial.

use serde::{Deserialize, Serialize};

use super::{Instrument, PARTIALS, Partial, Profile, held_note::HeldNote, profile::same_ratio};
use crate::{
    audio::{BLOCK, SAMPLE_RATE, StereoMut, flush},
    chance::Chance,
    dsp::{LANES, SinePairs, Swells, centre_and_side, width_at},
    event::{Note, NoteId},
    music::Music,
};

/// Enough for a chord of five and the tails of the one before it.
const VOICES: usize = 10;

/// Partials above this frequency are left out, well before they could fold back.
const HIGHEST: f32 = 16_000.0;

/// The instrument.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Harmonic {
    voices: [Voice; VOICES],
    swells: Swells,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Voice {
    note: HeldNote,
    /// Frequency of the note.
    hertz: f32,
    /// Share of the filter's sweep that is still ahead.
    sweep: f32,
    groups: [Group; PARTIALS / LANES],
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
        let samples = out.left.len();
        self.swells.advance(profile.motion_time, samples);
        let tide = profile.tide(music.transport);
        let mut tones = [[0.0; BLOCK]; 2];
        for (index, voice) in self.voices.iter_mut().enumerate() {
            if !voice.note.is_silent() {
                let motion = |partial| self.swells.gain(index * PARTIALS + partial, profile.motion);
                voice.render(profile, tide, motion, &mut tones, samples);
            }
        }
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

impl Voice {
    fn start(&mut self, note: Note, profile: &Profile, music: &Music) {
        // A voice that still sounds keeps its phases, so that taking it over cannot click.
        let fresh = self.note.is_silent();
        self.note.start(note, profile);
        self.sweep = 1.0;
        let chance = Chance::new(note.id.0);
        let random = |partial: usize, purpose| {
            chance.draw(note.element, partial as u64, purpose) as f64 / u64::MAX as f64
        };
        let fundamental = music.frequency(note.pitch);
        self.hertz = fundamental as f32;
        for (index, partial) in profile.partials.iter().enumerate() {
            let group = &mut self.groups[index / LANES];
            let lane = index % LANES;
            let hertz = fundamental * f64::from(partial.ratio);
            group.set(lane, partial, hertz as f32);

            // Every pair sways at its own rate, from its own place between the sides.
            let sway = f64::from(profile.detune) * (0.6 + 0.8 * random(index, "sway"));
            let sines = &mut group.sines;
            sines.tune(lane, [hertz - sway / 2.0, hertz + sway / 2.0]);
            if fresh {
                sines.place(lane, [random(index, "centre"), random(index, "side")]);
            }
        }
    }

    fn render(
        &mut self,
        profile: &Profile,
        tide: f32,
        motion: impl Fn(usize) -> f32,
        tones: &mut [[f32; BLOCK]; 2],
        samples: usize,
    ) {
        let seconds = samples as f32 / SAMPLE_RATE as f32;
        self.sweep = flush(self.sweep * (-4.6 * seconds / profile.sweep_time).exp());
        let filter = profile.filter(profile.sweep * self.sweep + tide);
        // The first partial keeps its level, so that a darker sound is not a quieter one and high
        // notes are as strong as low ones.
        let makeup = filter.gain(self.groups[0].hertz[0]).recip();
        let envelope = self.note.advance(profile, samples) * makeup;
        for (group, partials) in self.groups.iter_mut().zip(profile.partials.chunks(LANES)) {
            group.follow(partials, self.hertz);
        }
        for (index, group) in self.groups.iter_mut().enumerate() {
            let mut gains = [[0.0; LANES]; 2];
            for lane in 0..LANES {
                let hertz = group.hertz[lane];
                let swell = motion(index * LANES + lane);
                let gain = group.level[lane] * filter.gain(hertz) * swell * envelope;
                let [centre, side] = centre_and_side(width_at(hertz, profile.width));
                gains[0][lane] = gain * centre;
                gains[1][lane] = gain * side;
            }
            let tones = tones.each_mut().map(|tone| &mut tone[..samples]);
            group.sines.render(gains, tones);
            group.fade(seconds);
        }
    }
}

impl Group {
    fn set(&mut self, lane: usize, partial: &Partial, hertz: f32) {
        self.hertz[lane] = hertz;
        self.level[lane] = if hertz < HIGHEST { partial.level } else { 0.0 };
        self.damping[lane] = partial.damping;
    }

    /// Takes the present levels from the profile, whose partials belong to a note at `own` hertz.
    /// One that has given way to another is silent, and one that fades by itself goes its own way.
    fn follow(&mut self, partials: &[Partial], own: f32) {
        for (lane, partial) in partials.iter().enumerate() {
            let hertz = self.hertz[lane];
            if self.damping[lane] <= 0.0 {
                let stays = hertz < HIGHEST && same_ratio(hertz / own, partial.ratio);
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
    use crate::instruments::{InstrumentId, harmonics, testing::Player};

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
        player.profile.partials = harmonics(&[1.0, 0.25]);
        // Another partial in the same place belongs to the next note.
        player.profile.partials[2] = Partial::steady(3.5, 0.5);
        player.profile.sustain = 1.0;
        player.profile.level = 0.75;
        player.play(1.0);
        let after = player.play(1.0);
        for (ratio, level) in [(1.0, 1.5), (2.0, 0.375), (3.0, 0.0), (3.5, 0.0)] {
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
}
