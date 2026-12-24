//! Filtered oscillators: rich waveforms behind a low-pass that moves, for basses and leads.
//!
//! The waveforms are a mix and never a choice, so that one instrument can turn into another. A
//! companion a fraction of a hertz away, as strong as the sound is wide, moves it between the ears.
//! It cancels on a single speaker, so that nothing sways there.

use serde::{Deserialize, Serialize};

use super::{
    Instrument, Profile,
    gliding::{PHRASE_OVER, mellow},
    held_note::HeldNote,
};
use crate::{
    audio::{BLOCK, SAMPLE_RATE, StereoMut, flush},
    dsp::{Glide, Oscillator, StateVariable, Swells, Tone},
    event::{Note, NoteId},
    music::Music,
};

/// Enough for a bass note and the tails of those before it.
const VOICES: usize = 4;

/// The instrument.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subtractive {
    /// None once a voice is silent.
    voices: [Option<Voice>; VOICES],
    /// How many voices may sound together.
    polyphony: usize,
    /// Move the width of the pulse in each voice.
    swells: Swells,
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
    /// One channel for each oscillator.
    filter: StateVariable,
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
        }
    }
}

impl Instrument for Subtractive {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        let weight = |voice: &Option<Voice>| voice.as_ref().map_or(0.0, |v| v.note.weight());
        let voice = self.voices[..self.polyphony]
            .iter_mut()
            .min_by(|a, b| weight(a).total_cmp(&weight(b)))
            .expect("there is at least one voice");
        let hertz = music.frequency(note.pitch) as f32;
        voice
            .get_or_insert_with(|| Voice::new(hertz, profile))
            .start(note, hertz, profile);
    }

    fn note_off(&mut self, id: NoteId) {
        for voice in self.voices.iter_mut().flatten() {
            voice.note.release(id);
        }
    }

    fn render(&mut self, profile: &Profile, _music: &Music, out: StereoMut<'_>) {
        let samples = out.left.len();
        self.swells.advance(profile.motion_time, samples);
        for (index, slot) in self.voices.iter_mut().enumerate() {
            let Some(voice) = slot else { continue };
            let place = 2.0 * self.swells.gain(index, 1.0) - 1.0;
            let width = profile.waves.pulse_width + profile.waves.movement * place;
            let mut sound = [[0.0; BLOCK]; 2];
            voice.render(profile, width, sound.each_mut().map(|s| &mut s[..samples]));
            let sides = out.left.iter_mut().zip(&mut *out.right);
            for ((left, right), (main, companion)) in sides.zip(sound[0].iter().zip(&sound[1])) {
                *left += main + companion;
                *right += main - companion;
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

impl Voice {
    fn new(hertz: f32, profile: &Profile) -> Self {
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
            oscillators: [0.0, 0.25].map(|phase| Oscillator::new(phase, silent)),
            filter: StateVariable::new(profile.open_cutoff(profile.sweep), profile.resonance),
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
        self.note.start(note, profile);
    }

    /// Fills `sound` with the main oscillator and its companion.
    fn render(&mut self, profile: &Profile, pulse_width: f32, sound: [&mut [f32]; 2]) {
        let samples = sound[0].len();
        let seconds = samples as f32 / SAMPLE_RATE as f32;
        self.sweep = flush(self.sweep * (-4.6 * seconds / profile.sweep_time).exp());
        let octaves = profile.sweep * self.sweep;
        let hertz = self.pitch.towards(self.hertz, profile.glide, samples);
        // The fundamental keeps its level, so that a darker sound is not a quieter one.
        let makeup = profile.filter(octaves).gain(hertz).recip();
        let level = self.note.advance(samples) * mellow(hertz) * makeup;

        let [main, companion] = sound;
        let tone = |hertz, level| Tone {
            hertz,
            sawtooth: profile.waves.sawtooth * level,
            triangle: profile.waves.triangle * level,
            pulse: profile.waves.pulse * level,
            pulse_width,
        };
        self.oscillators[0].render(tone(hertz, level), main);
        let beside = tone(hertz + profile.detune, level * profile.width);
        self.oscillators[1].render(beside, companion);
        let cutoff = profile.open_cutoff(octaves);
        self.filter
            .low_pass(cutoff, profile.resonance, [main, companion]);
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
        Music::default().frequency(Pitch(pitch))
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
    fn filter_closes_after_the_start_of_a_note_and_keeps_the_fundamental() {
        let mut player = Player::new(InstrumentId::Velvet);
        player.profile = Profile {
            // The envelope is at rest before the filter is.
            decay: 0.05,
            waves: player.profile.waves,
            cutoff: 300.0,
            sweep: 2.0,
            sweep_time: 2.0,
            ..Profile::PLAIN
        };
        player.press(LOW);
        let heard = player.play(3.0);
        let [early, late] = [0.3, 2.5].map(|start| heard.between(start, start + 0.2));
        let level = |heard: &Recording, n: f64| heard.amplitude(n * hertz(LOW));
        assert!(level(&early, 2.0) > level(&late, 2.0) * 1.5);
        let change = level(&early, 1.0) / level(&late, 1.0);
        assert!((change - 1.0).abs() < 0.02, "{change}");
    }

    #[test]
    fn companion_moves_the_sound_between_the_ears_and_not_on_a_single_speaker() {
        let mut lead = Player::new(InstrumentId::GlidingString);
        lead.press(LOW);
        lead.play(6.0);
        let levels: Vec<_> = (0..70)
            .map(|_| {
                let heard = lead.play(0.1);
                let mut single = heard.clone();
                for (left, right) in single.left.iter_mut().zip(&heard.right) {
                    *left += right;
                }
                [&heard, &heard.swapped(), &single].map(|heard| heard.amplitude(hertz(LOW)))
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
            // More notes than voices.
            for pitch in 31..=31 + VOICES as u8 {
                bass.strike(pitch, 127);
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
        let mut player = Player::new(InstrumentId::Reedy);
        player.press(38);
        player.play(10.0);
        let levels: Vec<_> = (0..60)
            .map(|_| {
                let heard = player.play(1.0);
                [1.0, 2.0].map(|n| heard.amplitude(n * hertz(38)))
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
        assert!(range(0) < 0.1, "{levels:?}");
        assert!((3.0..12.0).contains(&range(1)), "{levels:?}");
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

    #[test]
    fn typical_phrase_is_steady_and_as_loud_as_other_elements() {
        let mut lead = Player::new(InstrumentId::GlidingString);
        let mut heard = Recording::default();
        for pitch in [69, 72, 77, 74, 69, 72] {
            lead.press(pitch);
            heard = heard.then(lead.play(2.0));
        }
        let loudness = heard.loudness();
        assert!((-24.5..-21.5).contains(&loudness), "{loudness}");
        lead.play(5.0);
        let depth = lead.play(20.0).tremble();
        assert!(depth < 0.01, "{depth}");
    }
}
