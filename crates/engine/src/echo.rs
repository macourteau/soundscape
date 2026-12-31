//! What the composer decides about the shared echoes.

use serde::{Deserialize, Serialize};

use crate::{
    audio::SAMPLE_RATE,
    element::Element,
    time::{Tempo, seconds},
};

/// The length of a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteValue {
    /// One beat.
    Quarter,
    /// Three quarters of a beat.
    DottedEighth,
}

impl NoteValue {
    /// How many beats it lasts.
    #[must_use]
    pub const fn beats(self) -> f64 {
        match self {
            Self::Quarter => 1.0,
            Self::DottedEighth => 0.75,
        }
    }

    /// How many seconds it lasts, to the nearest pair of ticks.
    pub(crate) fn seconds(self, tempo: Tempo) -> f64 {
        const PAIRS: f64 = SAMPLE_RATE as f64 / 2.0;
        (tempo.samples_per_beat() / 2.0 * self.beats()).round() / PAIRS
    }
}

/// The short echoes. All tracks send to the one in use, and none to the others.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum ShortEcho {
    /// Repeats on every beat, each where the sound was.
    #[default]
    Steady,
    /// Quicker repeats, which lean to the left and to the right in turn.
    PingPong,
}

impl ShortEcho {
    /// Time between its repeats.
    #[must_use]
    pub const fn interval(self) -> NoteValue {
        match self {
            Self::Steady => NoteValue::Quarter,
            Self::PingPong => NoteValue::DottedEighth,
        }
    }

    /// The one that is not this one.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Steady => Self::PingPong,
            Self::PingPong => Self::Steady,
        }
    }
}

/// What the long echo does. It repeats one phrase at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum LongEcho {
    /// It gets the notes that an element starts from now on, and forgets everything before. That
    /// must have been silent already, [`Repeats::FADE`] after it ended.
    Opens {
        /// The element that plays the phrase.
        element: Element,
        /// How the phrase comes back.
        repeats: Repeats,
    },
    /// The phrase is over. Notes that start later are not repeated.
    Closes,
    /// No more repeats: what is still heard fades out. It also closes.
    Ends,
}

/// How a phrase comes back from the long echo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct Repeats {
    /// Samples until the first repeat, and from each to the next: some bars at the tempo of the
    /// moment, as the short echo in use counts them. It stays the same when the tempo changes, so
    /// that the phrase comes back as it was.
    pub delay: u32,
    /// How many there are.
    pub count: u8,
}

impl Repeats {
    /// The most repeats of a phrase.
    pub const MOST: usize = 3;

    /// How far back the long echo reaches, in ticks: 32 seconds, which is 4 bars at the slowest
    /// tempo.
    pub const REACH: u32 = seconds(32) as u32;

    /// Samples in which the long echo falls silent when it ends: two seconds.
    pub const FADE: u32 = seconds(2) as u32;

    /// As many repeats as the echo can hold, at a distance of 1 to 4 bars.
    ///
    /// Tones make whole cycles in the interval of the short echo, which is rounded to its samples.
    /// Bars that were not made of the same intervals would be up to 0.4 ms away from them, a third
    /// of a cycle at 800 Hz, and a repeat could take the tone away that it meets.
    #[must_use]
    pub fn every(bars: u32, tempo: Tempo, short: ShortEcho) -> Self {
        let interval = short.interval();
        let intervals = f64::from(4 * bars) / interval.beats();
        let ticks = interval.seconds(tempo) * f64::from(SAMPLE_RATE);
        let delay = (intervals * ticks).round() as u32;
        let count = (Self::REACH / delay).min(Self::MOST as u32) as u8;
        Self { delay, count }
    }

    /// Samples from a sound to its last repeat.
    pub(crate) fn length(self) -> u64 {
        u64::from(self.count) * u64::from(self.delay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_repeats_stay_within_reach() {
        for (bpm, bars, seconds, count) in [
            (60, 1, 4, 3),
            (60, 2, 8, 3),
            (60, 4, 16, 2),
            (50, 4, 19, 1),
            (30, 1, 8, 3),
            (30, 4, 32, 1),
            (120, 4, 8, 3),
        ] {
            let repeats = Repeats::every(bars, Tempo::from_bpm(bpm), ShortEcho::Steady);
            let heard = (repeats.delay / 48_000, repeats.count);
            assert_eq!(heard, (seconds, count), "{bars} bars at {bpm}");
        }
    }
}
