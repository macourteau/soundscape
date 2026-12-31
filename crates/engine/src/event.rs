//! What the composer tells whoever plays its music, and what the page draws and MIDI files record.

use serde::{Deserialize, Serialize};

use crate::{
    echo::{LongEcho, ShortEcho},
    element::Element,
    harmony::{HarmonicPlan, Pitch},
    instruments::InstrumentId,
    time::{SampleTime, Tempo},
};

/// An event and the exact tick it happens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct TimedEvent {
    /// When it happens.
    pub time: SampleTime,
    /// What happens.
    pub event: Event,
}

/// One thing the composer decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Event {
    /// The tempo becomes this value. A gliding tempo is a series of these.
    Tempo(Tempo),
    /// A new harmonic plan applies.
    Harmony(HarmonicPlan),
    /// The element gets this instrument. It comes before the element's first note.
    Instrument {
        /// The element that changes.
        element: Element,
        /// Its new instrument.
        instrument: InstrumentId,
        /// Whether the previous instrument turns into it over a few minutes, together with the
        /// notes it holds. Otherwise only later notes use the new one, and notes already sounding
        /// finish in the previous one.
        gradual: bool,
    },
    /// A note starts.
    NoteOn(Note),
    /// A note is released. It may ring on.
    NoteOff {
        /// The element that plays the note.
        element: Element,
        /// The note to release.
        id: NoteId,
    },
    /// The sends fade to another short echo.
    ShortEcho(ShortEcho),
    /// The long echo opens for a phrase, closes or ends.
    LongEcho(LongEcho),
}

/// A note as it starts.
///
/// Elements that sound continuously, noise included, play long held notes. An instrument without
/// pitch ignores the note's pitch, except that percussion has one for each drum: its key in General
/// MIDI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct Note {
    /// Names the note until it is released.
    pub id: NoteId,
    /// The element that plays it.
    pub element: Element,
    /// Its pitch.
    pub pitch: Pitch,
    /// How strongly it is played.
    pub velocity: Velocity,
}

/// Identifies one note. Never used twice on a timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(transparent)]
pub struct NoteId(pub u32);

/// Strength of a note, from 1 to 127 as in MIDI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(transparent)]
pub struct Velocity(pub u8);

impl Velocity {
    /// The strength as a factor from 0 to 1.
    #[must_use]
    pub fn gain(self) -> f32 {
        f32::from(self.0) / 127.0
    }
}
