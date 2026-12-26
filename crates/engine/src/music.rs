//! The musical moment that instruments and effects play in.

use serde::{Deserialize, Serialize};

use crate::{
    audio::{Rate, SAMPLE_RATE},
    chance::Chance,
    echo::{Repeats, ShortEcho},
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
    /// The short echo that repeats most of what is played now.
    pub short_echo: ShortEcho,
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

    /// The frequency next to this one at which a tone adds to its own repeats in the short echo.
    ///
    /// A tone that still rings when its repeat arrives becomes louder or quieter, depending on where
    /// in their cycles the two meet. Half a cycle apart, the repeat takes the tone away, as if it
    /// broke off. A tone that makes whole cycles from one repeat to the next always meets them in
    /// step. The nearest one is at most half a cycle in that time away: 0.5 Hz at 60 beats a
    /// minute, and 1.3 Hz at the highest tempo. Low tones, where that could be heard as out of tune,
    /// stay as they are.
    #[must_use]
    pub fn in_step(&self, hertz: f64) -> f64 {
        const LOWEST: f64 = 250.0;
        if hertz < LOWEST {
            return hertz;
        }
        let interval = self.short_echo.interval();
        let seconds = interval.seconds(self.transport.tempo());
        (hertz * seconds).round() / seconds
    }

    /// Where a tone that has always sounded would be in its cycle at this moment, from 0 to 1.
    ///
    /// Tones that start there are in step with all others at their frequency: with what is left of
    /// an earlier note, and with every repeat of one if they are [`in_step`](Self::in_step) with the
    /// echo. At another distance in the cycle, a new note could take away the tone of one that still
    /// rings, and lose its own.
    pub(crate) fn cycle(&self, hertz: f64) -> f64 {
        let seconds = self.transport.time().0 as f64 / f64::from(SAMPLE_RATE);
        (hertz * seconds).fract()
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
            short_echo: ShortEcho::default(),
            long_echo: None,
            bass: 0.0,
        }
    }
}
