//! A plain tone: a sine with a little of its second and third harmonics.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::{Definition, Instrument, Profile};
use crate::{
    audio::{SAMPLE_RATE, StereoMut},
    element::Element,
    event::{Note, NoteId},
    music::Music,
};

pub(super) const DEFINITION: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        attack: 1.5,
        release: 2.5,
        brightness: 0.5,
        reverb_send: 0.4,
        echo_send: 0.2,
        ..Profile::PLAIN
    },
    effects: &[],
};

/// Enough for a held note and the tails of those before it.
const VOICES: usize = 4;

/// Peak of one voice at full strength.
const PEAK: f32 = 0.3;

/// 100 dB below a full-strength voice.
const SILENT: f32 = 1e-5;

/// The instrument.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Tone {
    voices: [Voice; VOICES],
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Voice {
    /// The held note, or none once it is released.
    note: Option<NoteId>,
    /// Position in the cycle, from 0 to 1.
    phase: f64,
    /// Cycles per sample.
    step: f64,
    level: f32,
    /// Where the level is heading: the note's strength, or zero once released.
    target: f32,
    /// Fraction of the remaining distance that the level covers per sample.
    attack: f32,
    release: f32,
}

/// The per-sample fraction that covers all but 1% of a distance in `seconds`.
fn approach(seconds: f32) -> f32 {
    let time_constant = seconds / 4.6 * SAMPLE_RATE as f32;
    1.0 - (-1.0 / time_constant).exp()
}

impl Instrument for Tone {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        // Released voices are taken before held ones, the quietest first. The voice goes on from
        // its present level and phase, so taking it cannot click.
        let voice = self
            .voices
            .iter_mut()
            .min_by(|a, b| {
                let held = a.note.is_some().cmp(&b.note.is_some());
                held.then(a.level.total_cmp(&b.level))
            })
            .expect("there is at least one voice");
        voice.note = Some(note.id);
        voice.step = music.frequency(note.pitch) / f64::from(SAMPLE_RATE);
        voice.target = note.velocity.gain();
        voice.attack = approach(profile.attack);
        voice.release = approach(profile.release);
    }

    fn note_off(&mut self, id: NoteId) {
        for voice in &mut self.voices {
            if voice.note == Some(id) {
                voice.note = None;
                voice.target = 0.0;
            }
        }
    }

    fn render(&mut self, profile: &Profile, _music: &Music, out: StereoMut<'_>) {
        for voice in &mut self.voices {
            if voice.is_silent() {
                continue;
            }
            let rate = if voice.note.is_some() {
                voice.attack
            } else {
                voice.release
            };
            for (left, right) in out.left.iter_mut().zip(out.right.iter_mut()) {
                voice.level += (voice.target - voice.level) * rate;
                let angle = voice.phase * TAU;
                let upper = (angle * 2.0).sin() * 0.3 + (angle * 3.0).sin() * 0.15;
                let sample = angle.sin() as f32 + upper as f32 * profile.brightness;
                let sample = sample * voice.level * PEAK;
                *left += sample;
                *right += sample;
                voice.phase = (voice.phase + voice.step).fract();
            }
        }
    }

    fn is_silent(&self) -> bool {
        self.voices.iter().all(Voice::is_silent)
    }
}

impl Voice {
    fn is_silent(&self) -> bool {
        self.note.is_none() && self.level < SILENT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::{BLOCK, StereoBlock},
        event::Velocity,
        harmony::Pitch,
    };

    const A440: Note = Note {
        id: NoteId(1),
        element: Element::Drone,
        pitch: Pitch(69),
        velocity: Velocity(127),
    };

    /// Renders whole blocks for at least `seconds` and returns the left channel.
    fn play(tone: &mut Tone, seconds: f32) -> Vec<f32> {
        let blocks = (seconds * SAMPLE_RATE as f32) as usize / BLOCK + 1;
        let mut heard = Vec::with_capacity(blocks * BLOCK);
        for _ in 0..blocks {
            let mut block = StereoBlock::SILENCE;
            tone.render(
                &DEFINITION.profile,
                &Music::default(),
                block.slice_mut(0..BLOCK),
            );
            heard.extend(block.left);
        }
        heard
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |peak, s| peak.max(s.abs()))
    }

    #[test]
    fn plays_the_pitch_of_the_note() {
        let mut tone = Tone::default();
        tone.note_on(A440, &DEFINITION.profile, &Music::default());
        let heard = play(&mut tone, 1.0);
        let rising = heard.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0);
        let hertz = rising.count() as f32 * SAMPLE_RATE as f32 / heard.len() as f32;
        assert!((hertz - 440.0).abs() < 2.0, "{hertz}");
    }

    #[test]
    fn fades_in_and_is_silent_after_its_release() {
        let mut tone = Tone::default();
        assert!(tone.is_silent());
        tone.note_on(A440, &DEFINITION.profile, &Music::default());
        assert!(!tone.is_silent());
        let heard = play(&mut tone, DEFINITION.profile.attack);
        assert!(peak(&heard[..480]) < 0.02);
        assert!(peak(&heard[heard.len() - 480..]) > 0.25);

        tone.note_off(NoteId(2));
        assert!(peak(&play(&mut tone, 0.1)) > 0.25, "another note's release");
        tone.note_off(A440.id);
        play(&mut tone, DEFINITION.profile.release * 3.0);
        assert!(tone.is_silent());
        assert!(peak(&play(&mut tone, 0.01)).abs() < f32::EPSILON);
    }

    #[test]
    fn notes_that_start_together_all_sound() {
        let mut tone = Tone::default();
        for id in 0..VOICES as u32 {
            let note = Note {
                id: NoteId(id),
                ..A440
            };
            tone.note_on(note, &DEFINITION.profile, &Music::default());
        }
        assert!(tone.voices.iter().all(|voice| voice.note.is_some()));
    }

    #[test]
    fn allocates_nothing_while_playing() {
        let mut tone = Tone::default();
        let mut block = StereoBlock::SILENCE;
        let allocations = allocation_counter::measure(|| {
            tone.note_on(A440, &DEFINITION.profile, &Music::default());
            tone.render(
                &DEFINITION.profile,
                &Music::default(),
                block.slice_mut(0..BLOCK),
            );
            tone.note_off(A440.id);
        });
        assert_eq!(allocations.count_total, 0);
    }
}
