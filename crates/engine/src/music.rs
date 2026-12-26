//! The musical moment that instruments and effects play in.

use serde::{Deserialize, Serialize};

use crate::{
    audio::Rate,
    chance::Chance,
    echo::Repeats,
    harmony::{Chord, HarmonicPlan, Mode, PitchClass, Tuning},
    time::{SampleTime, Tempo},
    transport::Transport,
};

/// Everything an instrument or effect may know about the music around it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Music {
    /// How many samples the sound has per second.
    pub rate: Rate,
    /// Decides how sound moves by itself.
    pub chance: Chance,
    /// The time, the beat and the tempo at the first sample about to be produced.
    pub transport: Transport,
    /// The current and next chord.
    pub harmony: HarmonicPlan,
    /// Turns pitches into frequencies.
    pub tuning: Tuning,
    /// How the long echo repeats a phrase, and when it opened for it. None once it has ended.
    pub long_echo: Option<(SampleTime, Repeats)>,
    /// Whether the bass is there to play the lows, from 0, when it is switched off, to 1. It takes
    /// some seconds from one to the other.
    pub bass: f32,
}

impl Music {
    /// Frequency of a pitch, in hertz.
    #[must_use]
    pub fn frequency(&self, pitch: crate::harmony::Pitch) -> f64 {
        self.tuning.frequency(pitch, self.harmony.key)
    }
}

impl Default for Music {
    /// The start of a timeline. The composer's first events replace the harmony before any
    /// note sounds.
    fn default() -> Self {
        let key = PitchClass::D;
        let chord = Chord::new(key, &[7]);
        Self {
            rate: Rate::CLOCK,
            chance: Chance::new(0),
            transport: Transport::start(Tempo::from_bpm(60)),
            harmony: HarmonicPlan {
                key,
                mode: Mode::Dorian,
                chord,
                chord_ends: SampleTime(0),
                next: chord,
                next_ends: SampleTime(0),
            },
            tuning: Tuning::EQUAL,
            long_echo: None,
            bass: 0.0,
        }
    }
}
