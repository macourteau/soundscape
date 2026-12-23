//! The musical moment that instruments and effects play in.

use serde::{Deserialize, Serialize};

use crate::{
    event::Event,
    harmony::{Chord, HarmonicPlan, Mode, PitchClass, Tuning},
    time::{SampleTime, Tempo},
};

/// Everything an instrument or effect may know about the music around it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Music {
    /// Time of the first sample about to be produced.
    pub time: SampleTime,
    /// Speed of the beat.
    pub tempo: Tempo,
    /// The current and next chord.
    pub harmony: HarmonicPlan,
    /// Turns pitches into frequencies.
    pub tuning: Tuning,
}

impl Music {
    /// Frequency of a pitch, in hertz.
    #[must_use]
    pub fn frequency(&self, pitch: crate::harmony::Pitch) -> f64 {
        self.tuning.frequency(pitch, self.harmony.key)
    }

    /// Follows a tempo or harmony event. Others do not concern it.
    pub(crate) fn follow(&mut self, event: &Event) {
        match event {
            Event::Tempo(tempo) => self.tempo = *tempo,
            Event::Harmony(plan) => self.harmony = *plan,
            Event::Instrument { .. } | Event::NoteOn(_) | Event::NoteOff { .. } => {}
        }
    }
}

impl Default for Music {
    /// The start of a timeline. The composer's first events replace the tempo and harmony before
    /// any note sounds.
    fn default() -> Self {
        let key = PitchClass::D;
        let chord = Chord::new(key, &[7]);
        Self {
            time: SampleTime(0),
            tempo: Tempo::from_bpm(60),
            harmony: HarmonicPlan {
                key,
                mode: Mode::Dorian,
                chord,
                chord_ends: SampleTime(0),
                next: chord,
                next_ends: SampleTime(0),
            },
            tuning: Tuning::EQUAL,
        }
    }
}
