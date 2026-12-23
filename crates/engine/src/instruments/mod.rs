//! Instruments turn notes into sound.
//!
//! To add one: write its module with a type that implements [`Instrument`], then add it to
//! [`InstrumentId`] and [`AnyInstrument`]. The compiler points at every place that needs it.

mod bells;
mod gliding;
mod leads;
#[cfg(test)]
mod listen;
mod profile;
mod struck;
mod tone;

use serde::{Deserialize, Serialize};

use crate::{
    audio::StereoMut,
    effects::SlotSettings,
    element::Element,
    event::{Note, NoteId},
    music::Music,
};
use gliding::Gliding;
pub use profile::{PARTIALS, Partial, Profile, harmonics};
use struck::Struck;
use tone::Tone;

/// A synthesis method that is playing.
///
/// All of its state must be serialized, because a snapshot copies it, except caches that can be
/// computed again. It must not allocate memory after it is created.
pub trait Instrument {
    /// Starts a note on the next sample rendered. The note keeps the envelope and harmonics that
    /// the profile has at this moment.
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music);

    /// Releases a note. A note the instrument is not playing is ignored: after a change of
    /// instrument, releases reach both the outgoing and the incoming one.
    fn note_off(&mut self, id: NoteId);

    /// Adds the next `out.left.len()` samples to `out`.
    ///
    /// The length varies up to one block, because blocks are split where events happen.
    fn render(&mut self, profile: &Profile, music: &Music, out: StereoMut<'_>);

    /// Whether every note has faded, so that an outgoing instrument can be removed.
    fn is_silent(&self) -> bool;
}

/// What an instrument is made of.
#[derive(Debug)]
pub struct Definition {
    /// The element it plays.
    pub element: Element,
    /// Its settings.
    pub profile: Profile,
    /// The effects on its track, in order.
    pub effects: &'static [SlotSettings],
}

/// Names an instrument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum InstrumentId {
    /// A plain tone for the drone.
    Tone,
    /// Struck glass bowls.
    SmallGlass,
    /// Small cast bells.
    Bronze,
    /// A dark, plucked string.
    SoftPluck,
    /// A sine that glides from note to note.
    GlidingSine,
}

impl InstrumentId {
    /// Every instrument.
    pub const ALL: [Self; 5] = [
        Self::Tone,
        Self::SmallGlass,
        Self::Bronze,
        Self::SoftPluck,
        Self::GlidingSine,
    ];

    /// What the instrument is made of.
    #[must_use]
    pub const fn definition(self) -> &'static Definition {
        match self {
            Self::Tone => &tone::DEFINITION,
            Self::SmallGlass => &bells::SMALL_GLASS,
            Self::Bronze => &bells::BRONZE,
            Self::SoftPluck => &leads::SOFT_PLUCK,
            Self::GlidingSine => &leads::GLIDING_SINE,
        }
    }

    /// Creates the instrument, silent.
    #[must_use]
    pub fn build(self) -> AnyInstrument {
        match self {
            Self::Tone => AnyInstrument::Tone(Tone::default()),
            Self::SmallGlass | Self::Bronze | Self::SoftPluck => {
                AnyInstrument::Struck(Struck::default())
            }
            Self::GlidingSine => AnyInstrument::Gliding(Gliding::default()),
        }
    }
}

/// Any instrument, in a form a snapshot can hold.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AnyInstrument {
    /// See [`InstrumentId::Tone`].
    Tone(Tone),
    /// Sounds that ring on after a strike.
    Struck(Struck),
    /// One tone that glides from note to note.
    Gliding(Gliding),
}

impl AnyInstrument {
    /// The instrument inside.
    #[must_use]
    pub fn get(&self) -> &dyn Instrument {
        match self {
            Self::Tone(tone) => tone,
            Self::Struck(struck) => struck,
            Self::Gliding(gliding) => gliding,
        }
    }

    /// The instrument inside, for playing.
    pub fn get_mut(&mut self) -> &mut dyn Instrument {
        match self {
            Self::Tone(tone) => tone,
            Self::Struck(struck) => struck,
            Self::Gliding(gliding) => gliding,
        }
    }
}

/// A set of instruments. In messages it is a list.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(from = "Vec<InstrumentId>", into = "Vec<InstrumentId>")]
pub struct InstrumentSet(#[cfg_attr(feature = "typescript", tsify(type = "InstrumentId[]"))] u64);

impl InstrumentSet {
    /// Every instrument that can play this element.
    #[must_use]
    pub fn all_for(element: Element) -> Self {
        InstrumentId::ALL
            .into_iter()
            .filter(|id| id.definition().element == element)
            .collect()
    }

    /// Whether the set holds no instrument.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether every instrument in this set is also in `other`.
    #[must_use]
    pub const fn is_subset_of(self, other: Self) -> bool {
        self.0 & !other.0 == 0
    }

    /// The instruments in the set, always in the same order.
    pub fn iter(self) -> impl Iterator<Item = InstrumentId> {
        InstrumentId::ALL
            .into_iter()
            .filter(move |&id| self.0 & (1 << id as u64) != 0)
    }
}

impl FromIterator<InstrumentId> for InstrumentSet {
    fn from_iter<I: IntoIterator<Item = InstrumentId>>(ids: I) -> Self {
        Self(ids.into_iter().fold(0, |bits, id| bits | 1 << id as u64))
    }
}

impl From<Vec<InstrumentId>> for InstrumentSet {
    fn from(ids: Vec<InstrumentId>) -> Self {
        ids.into_iter().collect()
    }
}

impl From<InstrumentSet> for Vec<InstrumentId> {
    fn from(set: InstrumentSet) -> Self {
        set.iter().collect()
    }
}
