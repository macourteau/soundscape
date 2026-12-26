//! Filtered oscillators: rich waveforms behind a low-pass that moves, for basses and leads. Without
//! drive the filter is a plain one. A driven one is a [`Ladder`], which bends them as well.
//!
//! The waveforms are a mix and never a choice, so that one instrument can turn into another. A
//! companion a fraction of a hertz away, as strong as the sound is wide, moves it between the ears.
//! It cancels on a single speaker, so that nothing sways there.

use std::mem;

use serde::{Deserialize, Serialize};

use super::{
    Instrument, Profile,
    gliding::{PHRASE_OVER, mellow},
    held_note::{HeldNote, repeated},
};
use crate::{
    audio::{MOST, Rate, SAMPLE_RATE, StereoMut, flush},
    dsp::{Glide, Ladder, LadderSetting, Oscillator, StateVariable, Swells, Tone, VOICES},
    event::{Note, NoteId},
    music::Music,
};

/// The lowest cutoff of the ladder as a multiple of the note. It is steep and would leave only a
/// sine further down, or odd harmonics alone if it is driven.
const LOWEST: f32 = 2.0;

/// From this drive on, the sound goes through the ladder alone. Below, the plain filter gives way to
/// it bit by bit, as when an instrument without drive turns into one with it.
const DRIVEN: f32 = 1.5;

/// The instrument.
///
/// The ladder has room for four oscillators. That is enough for a bass note and the tails of those
/// before it, or for the single voice of a lead with its companion.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subtractive {
    /// None once a voice is silent.
    voices: [Option<Voice>; VOICES],
    /// How many voices may sound together.
    polyphony: usize,
    /// Move the width of the pulse in each voice.
    swells: Swells,
    ladder: Ladder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Voice {
    note: HeldNote,
    /// Frequency in hertz, and where it is heading.
    pitch: Glide,
    hertz: f32,
    /// Share of the filter's sweep that is still ahead.
    sweep: f32,
    /// The main one and its companion.
    oscillators: [Oscillator; 2],
    /// How hard the note is played, on the way there from the one before.
    strength: Glide,
    /// The filter without drive, with one channel for each oscillator.
    plain: StateVariable,
    /// Gains of both at the last sample rendered, behind the ladder and behind the plain filter.
    gains: [[f32; 2]; 2],
}

impl Subtractive {
    /// Lets notes overlap.
    pub(super) fn polyphonic() -> Self {
        Self::with_polyphony(VOICES)
    }

    /// Glides from note to note within a phrase, on a single voice.
    pub(super) fn gliding() -> Self {
        Self::with_polyphony(1)
    }

    fn with_polyphony(polyphony: usize) -> Self {
        Self {
            voices: [const { None }; VOICES],
            polyphony,
            swells: Swells::default(),
            ladder: Ladder::default(),
        }
    }
}

impl Instrument for Subtractive {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        let hertz = music.in_step(music.frequency(note.pitch)) as f32;
        let voices = self.voices.iter().flatten();
        let voices = voices.map(|voice| (&voice.note, voice.hertz, &voice.oscillators));
        let before = repeated(voices, hertz)
            .map(|oscillators| oscillators.each_ref().map(Oscillator::in_step));
        let weight = |voice: &Option<Voice>| voice.as_ref().map_or(0.0, |v| v.note.weight());
        let voice = self.voices[..self.polyphony]
            .iter_mut()
            .min_by(|a, b| weight(a).total_cmp(&weight(b)))
            .expect("there is at least one voice");
        voice
            .get_or_insert_with(|| Voice::new(hertz, before, profile, music.rate))
            .start(note, hertz, profile);
    }

    fn note_off(&mut self, id: NoteId) {
        for voice in self.voices.iter_mut().flatten() {
            voice.note.release(id);
        }
    }

    fn give_way(&mut self, seconds: f32) {
        for voice in self.voices.iter_mut().flatten() {
            voice.note.give_way(seconds);
        }
    }

    fn render(&mut self, profile: &Profile, music: &Music, mut out: StereoMut<'_>) {
        let (samples, ticks) = (out.left.len(), out.ticks);
        self.swells.advance(profile.motion_time, ticks);
        if self.is_silent() {
            return;
        }
        let bent = (profile.drive / DRIVEN).min(1.0);
        // Overlapping voices leave no room for companions.
        let lanes = |index: usize| (index..VOICES).step_by(self.polyphony);
        let mut sounds = [[0.0; MOST]; VOICES];
        let mut settings =
            [LadderSetting::new(profile.cutoff, profile.resonance, profile.drive); VOICES];
        let mut levels = [0.0; VOICES];
        for (index, slot) in self.voices.iter_mut().enumerate() {
            let Some(voice) = slot else { continue };
            let place = 2.0 * self.swells.gain(index, 1.0) - 1.0;
            let width = profile.waves.pulse_width + profile.waves.movement * place;
            let octaves = voice.advance(profile, ticks);
            let cutoff = profile.open_cutoff(octaves);
            let level = voice.level(profile, ticks);
            let hertz = voice.pitch.value();
            let setting =
                LadderSetting::new(cutoff.max(hertz * LOWEST), profile.resonance, profile.drive);
            // The fundamental keeps its level, so that a darker sound is not a quieter one.
            levels[index] = level * bent / setting.gain(hertz);
            let tones = [hertz, hertz + profile.detune].map(|hertz| Tone {
                hertz,
                sawtooth: profile.waves.sawtooth,
                triangle: profile.waves.triangle,
                pulse: profile.waves.pulse,
                pulse_width: width,
            });
            for ((lane, oscillator), tone) in lanes(index).zip(&mut voice.oscillators).zip(tones) {
                oscillator.render(tone, music.rate, &mut sounds[lane][..samples]);
                settings[lane] = setting;
            }
            if bent < 1.0 {
                let mut plain = [[0.0; MOST]; 2];
                for (plain, lane) in plain.iter_mut().zip(lanes(index)) {
                    *plain = sounds[lane];
                }
                let parts = plain.each_mut().map(|sound| &mut sound[..samples]);
                voice
                    .plain
                    .low_pass(cutoff, profile.resonance, music.rate, parts);
                let level = level * (1.0 - bent) / profile.filter(octaves).gain(hertz);
                add(plain.iter(), &mut voice.gains[1], level, profile, &mut out);
            }
        }
        if bent > 0.0 {
            let parts = sounds.each_mut().map(|sound| &mut sound[..samples]);
            self.ladder.low_pass(settings, music.rate, parts);
        }
        for (index, slot) in self.voices.iter_mut().enumerate() {
            let Some(voice) = slot else { continue };
            if bent > 0.0 {
                let sounds = lanes(index).map(|lane| &sounds[lane]);
                add(
                    sounds,
                    &mut voice.gains[0],
                    levels[index],
                    profile,
                    &mut out,
                );
            }
            if voice.note.is_silent() {
                *slot = None;
            }
        }
    }

    fn is_silent(&self) -> bool {
        self.voices.iter().all(Option::is_none)
    }
}

/// Adds the main oscillator, and its companion if there is one, while their gains move to this level.
fn add<'a>(
    sounds: impl Iterator<Item = &'a [f32; MOST]>,
    gains: &mut [f32; 2],
    level: f32,
    profile: &Profile,
    out: &mut StereoMut<'_>,
) {
    let sides = [(1.0, 1.0), (profile.width, -1.0)];
    for ((sound, gain), (strength, sign)) in sounds.zip(gains).zip(sides) {
        let to = level * strength;
        let from = mem::replace(gain, to);
        let step = (to - from) / out.left.len() as f32;
        let out = out.left.iter_mut().zip(&mut *out.right);
        for (sample, ((left, right), sound)) in out.zip(sound).enumerate() {
            let sound = sound * (from + step * (sample + 1) as f32);
            *left += sound;
            *right += sound * sign;
        }
    }
}

impl Voice {
    /// A silent voice, with oscillators that go on from others if there are any.
    fn new(hertz: f32, before: Option<[Oscillator; 2]>, profile: &Profile, rate: Rate) -> Self {
        let silent = Tone {
            hertz,
            pulse_width: profile.waves.pulse_width,
            ..Tone::default()
        };
        Self {
            note: HeldNote::default(),
            pitch: Glide::at(hertz),
            hertz,
            sweep: 1.0,
            // A quarter of a cycle apart, they are equally strong in both ears.
            oscillators: before
                .unwrap_or_else(|| [0.0, 0.25].map(|phase| Oscillator::new(phase, silent))),
            strength: Glide::default(),
            plain: StateVariable::new(profile.open_cutoff(profile.sweep), profile.resonance, rate),
            gains: [[0.0; 2]; 2],
        }
    }

    /// Starts a note. While the one before is still heard, the pitch glides on from there and the
    /// filter stays where it is.
    fn start(&mut self, note: Note, hertz: f32, profile: &Profile) {
        self.hertz = hertz;
        if self.note.height() < PHRASE_OVER {
            self.pitch = Glide::at(hertz);
            self.sweep = 1.0;
        }
        if self.note.is_silent() {
            self.strength = Glide::at(note.velocity.gain());
        }
        self.note.start(note, profile);
    }

    /// Moves pitch and filter on by some ticks, and returns how many octaves above its cutoff the
    /// filter is then.
    fn advance(&mut self, profile: &Profile, ticks: usize) -> f32 {
        let seconds = ticks as f32 / SAMPLE_RATE as f32;
        self.sweep = flush(self.sweep * (-4.6 * seconds / profile.sweep_time).exp());
        self.pitch.towards(self.hertz, profile.glide, ticks);
        profile.sweep * self.sweep
    }

    /// Moves the envelope on by some ticks, and returns the gain behind the filter then. There it
    /// leaves alone how far the ladder bends the sound, which has the same color from start to end.
    fn level(&mut self, profile: &Profile, ticks: usize) -> f32 {
        /// Seconds until it is as strong as a note that takes over at another velocity. Nothing
        /// behind the filter would soften a step. The envelope has none, and following it slowly
        /// would only make every note start late.
        const FOLLOWS: f32 = 0.02;
        self.note.advance(profile, ticks);
        let strength = self.strength.towards(self.note.strength(), FOLLOWS, ticks);
        self.note.height() * strength * profile.level * mellow(self.pitch.value())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        harmony::Pitch,
        instruments::{InstrumentId, Waves, testing::Player},
        test_sound::{Recording, spectrum},
    };

    const LOW: u8 = 62;
    const HIGH: u8 = 69;

    fn hertz(pitch: u8) -> f64 {
        let music = Music::default();
        music.in_step(music.frequency(Pitch(pitch)))
    }

    #[test]
    fn waveforms_add_up_and_the_filter_keeps_the_fundamental() {
        let mut player = Player::new(InstrumentId::Velvet);
        player.profile = Profile {
            waves: Waves {
                sawtooth: 0.5,
                pulse: 0.5,
                ..Waves::NONE
            },
            cutoff: 500.0,
            resonance: 1.5,
            ..Profile::PLAIN
        };
        player.press(LOW);
        for brightness in [0.2, 0.5, 1.0] {
            player.profile.brightness = brightness;
            player.play(0.5);
            let heard = player.play(1.0);
            let filter = player.profile.filter(0.0);
            // A square has only the odd harmonics of a sawtooth.
            for (n, strength) in [(1.0, 1.0), (2.0, 0.25), (3.0, 1.0 / 3.0), (4.0, 0.125)] {
                let hertz = hertz(LOW) as f32;
                let expected =
                    100.0 / 127.0 * strength * filter.gain(n * hertz) / filter.gain(hertz);
                let level = heard.amplitude(f64::from(n * hertz));
                assert!(
                    (level - expected).abs() < 0.01,
                    "{brightness} {n}: {level} for {expected}"
                );
            }
        }
    }

    #[test]
    fn brightness_hardly_changes_how_loud_a_driven_note_is() {
        for (id, pitch) in [
            (InstrumentId::Velvet, 38),
            (InstrumentId::GlidingString, 69),
            (InstrumentId::HollowGlide, 69),
        ] {
            let loudness = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0].map(|brightness| {
                let mut player = Player::new(id);
                player.profile.brightness = brightness;
                player.press(pitch);
                player.play(4.0);
                player.play(1.0).loudness()
            });
            println!("{id:?}: {loudness:.1?}");
            let [low, high] =
                [f32::min, f32::max].map(|pick| loudness.into_iter().fold(loudness[0], pick));
            // A brighter bass has more harmonics, so without any drive it would also get 2.5 dB louder.
            assert!(high - low < 3.5, "{id:?}: {loudness:?}");
        }
    }

    #[test]
    fn notes_of_a_bass_overlap_and_those_of_a_gliding_lead_become_each_other() {
        let mut bass = Player::new(InstrumentId::Velvet);
        bass.press(LOW);
        bass.play(0.5);
        bass.press(HIGH);
        bass.play(0.1);
        let heard = bass.play(0.5);
        assert!(heard.amplitude(hertz(LOW)) > heard.amplitude(hertz(HIGH)) * 0.5);

        let mut lead = Player::new(InstrumentId::GlidingString);
        let is_at = |lead: &mut Player, [here, there]: [u8; 2]| {
            let heard = lead.play(0.05);
            heard.amplitude(hertz(here)) > heard.amplitude(hertz(there)) * 3.0
        };
        lead.press(LOW);
        lead.play(1.0);
        lead.press(HIGH);
        lead.release(LOW);
        assert!(is_at(&mut lead, [LOW, HIGH]), "it starts at the last one");
        lead.play(0.4);
        assert!(is_at(&mut lead, [HIGH, LOW]), "it arrives and is held");
        lead.release(HIGH);
        lead.play(4.0);
        lead.press(LOW);
        assert!(is_at(&mut lead, [LOW, HIGH]), "a phrase begins afresh");
    }

    #[test]
    fn both_filters_close_after_the_start_of_a_note_and_keep_the_fundamental() {
        // What a drive takes from the fundamental is only predicted.
        for (drive, cutoff, tolerance) in [(0.0, 300.0, 0.02), (DRIVEN, 600.0, 0.15)] {
            let mut player = Player::new(InstrumentId::Velvet);
            player.profile = Profile {
                // The envelope is at rest before the filter is.
                decay: 0.05,
                waves: player.profile.waves,
                drive,
                cutoff,
                sweep: 2.0,
                sweep_time: 2.0,
                ..Profile::PLAIN
            };
            player.press(LOW);
            let heard = player.play(3.0);
            let [early, late] = [0.3, 2.5].map(|start| heard.between(start, start + 0.2));
            let level = |heard: &Recording, n: f64| heard.amplitude(n * hertz(LOW));
            assert!(level(&early, 2.0) > level(&late, 2.0) * 1.5, "{drive}");
            let change = level(&early, 1.0) / level(&late, 1.0);
            assert!((change - 1.0).abs() < tolerance, "{drive}: {change}");
        }
    }

    #[test]
    fn companion_moves_the_sound_between_the_ears_and_not_on_a_single_speaker() {
        let mut lead = Player::new(InstrumentId::GlidingString);
        lead.press(LOW);
        lead.play(6.0);
        let levels: Vec<_> = (0..70)
            .map(|_| {
                let heard = lead.play(0.1);
                [&heard, &heard.swapped(), &heard.mono()].map(|heard| heard.amplitude(hertz(LOW)))
            })
            .collect();
        let range = |ratio: fn(&[f32; 3]) -> f32| {
            let ratios = levels.iter().map(ratio);
            let [low, high] = [
                ratios.clone().fold(f32::MAX, f32::min),
                ratios.fold(0.0, f32::max),
            ];
            high / low
        };
        // From 0.15 more on one side to 0.15 more on the other.
        let expected = (1.15_f32 / 0.85).powi(2);
        let ears = range(|[left, right, _]| left / right);
        assert!((ears / expected - 1.0).abs() < 0.05, "{ears}");
        let single = range(|[.., single]| *single);
        assert!(single < 1.02, "{single}");
    }

    #[test]
    fn nothing_clicks_when_notes_start_change_and_end() {
        let mut lead = Player::new(InstrumentId::GlidingString);
        lead.strike(HIGH, 127);
        let attack = lead.play(1.0).sharpest_bend();
        let mut before = lead.play(1.0);
        let held = before.sharpest_bend();
        assert!(attack < held * 1.2, "{attack} {held}");
        for (pitch, velocity) in [(LOW, 50), (HIGH, 127)] {
            lead.strike(pitch, velocity);
            // A click would be where the two recordings meet.
            let after = lead.play(1.0);
            let bend = before.then(after.clone()).sharpest_bend();
            assert!(bend < held * 1.2, "{pitch}: {bend} {held}");
            before = after;
        }
        lead.release(HIGH);
        assert!(before.then(lead.play(5.0)).sharpest_bend() < held * 1.1);

        for id in [InstrumentId::Velvet, InstrumentId::Reedy] {
            let mut bass = Player::new(id);
            let mut before = Recording::default();
            // More notes than voices, so that the soft one at the end takes over from a loud one.
            for (pitch, velocity) in (31..).zip([127, 127, 127, 127, 20]) {
                bass.strike(pitch, velocity);
                let start = bass.play(0.01);
                let after = bass.play(0.3);
                let usual = before.sharpest_bend().max(after.sharpest_bend());
                let bend = before.then(start).sharpest_bend();
                assert!(bend < usual * 1.2, "{id:?} {pitch}: {bend} {usual}");
                before = after;
            }
        }
    }

    #[test]
    fn pulse_gets_wider_and_narrower_and_keeps_its_fundamental() {
        for (id, pitch) in [(InstrumentId::Reedy, 38), (InstrumentId::HollowGlide, 62)] {
            let mut player = Player::new(id);
            player.profile.sustain = 1.0;
            // Its companion moves a wide sound between the ears.
            player.profile.width = 0.0;
            // A driven filter makes up for the harmonics that come and go with the fundamental.
            player.profile.drive = 0.0;
            player.press(pitch);
            player.play(10.0);
            let levels: Vec<_> = (0..60)
                .map(|_| {
                    let heard = player.play(1.0);
                    [1.0, 2.0].map(|n| heard.amplitude(n * hertz(pitch)))
                })
                .collect();
            let range = |harmonic: usize| {
                let levels = levels.iter().map(|level| level[harmonic]);
                let [low, high] = [
                    levels.clone().fold(f32::MAX, f32::min),
                    levels.fold(0.0, f32::max),
                ];
                20.0 * (high / low).log10()
            };
            assert!(range(0) < 0.15, "{id:?}: {}", range(0));
            assert!((3.0..15.0).contains(&range(1)), "{id:?}: {}", range(1));
        }
    }

    #[test]
    fn nothing_buzzes_at_the_brightest_setting() {
        const LENGTH: usize = 1 << 15;
        let low = [
            (InstrumentId::Velvet, 31),
            (InstrumentId::Reedy, 31),
            (InstrumentId::GlidingString, 60),
        ];
        for (id, pitch) in low {
            let mut player = Player::new(id);
            player.profile.brightness = 1.0;
            player.press(pitch);
            let power = spectrum(&player.play(1.0).left[..LENGTH]);
            let above_4_khz = power[4_000 * LENGTH / SAMPLE_RATE as usize..]
                .iter()
                .sum::<f64>();
            let share = 10.0 * (above_4_khz / power.iter().sum::<f64>()).log10();
            assert!(share < -40.0, "{id:?}: {share} dB");
        }
    }
}
