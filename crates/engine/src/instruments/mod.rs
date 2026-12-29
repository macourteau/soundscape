//! Instruments turn notes into sound.
//!
//! To add one: write its [`Definition`] and add it to [`InstrumentId`]. If no method here can make
//! its sound, also write a module with a type that implements [`Instrument`] and add that to
//! [`AnyInstrument`]. The compiler and a test point at every place that needs it, except the scenes:
//! list it in those that it suits, or only listeners who allow it hear it.

mod bass;
mod bells;
mod drone;
mod drums;
mod electric_piano;
mod gliding;
mod harmonic;
mod held_note;
mod leads;
mod live;
mod noise;
mod pads;
mod piano;
mod profile;
mod struck;
mod subtractive;
#[cfg(test)]
mod testing;
mod tuned_noise;
mod unison;

use std::mem::discriminant;

use serde::{Deserialize, Serialize};

use crate::{
    audio::{SAMPLE_RATE, StereoMut},
    effects::SlotSettings,
    element::Element,
    event::{Note, NoteId},
    music::Music,
    time::{SampleTime, seconds},
};
pub(crate) use drums::Drum;
use drums::Drums;
use gliding::Gliding;
use harmonic::Harmonic;
pub use live::{LiveInstrument, Turn};
use noise::Noise;
use piano::Piano;
use profile::same_ratio;
pub use profile::{Case, Drift, PARTIALS, Partial, Profile, Waves, harmonics};
use struck::Struck;
use subtractive::Subtractive;
use tuned_noise::TunedNoise;
pub use unison::Unison;

/// Pairs of instruments that sound nearly the same although different methods make them. One hands
/// over to the other almost unnoticed, so this links two groups that turn into each other.
const BRIDGES: [[InstrumentId; 2]; 2] = [
    [InstrumentId::LongPluck, InstrumentId::SinePluck],
    [InstrumentId::SlowAnalogue, InstrumentId::Velvet],
];

/// Time in which one instrument turns into another that it resembles.
pub const MORPH: u64 = seconds(3 * 60);

/// A synthesis method that is playing.
///
/// All of its state can be serialized, except caches that can be computed again, so that a copy goes
/// on exactly. It must not allocate memory after it is created.
pub trait Instrument {
    /// Starts a note on the next sample rendered. [`Profile`] says what the note keeps of it.
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music);

    /// Releases a note. A note the instrument is not playing is ignored: after a change of
    /// instrument, releases reach both the outgoing and the incoming one.
    fn note_off(&mut self, id: NoteId);

    /// Lets every note give way within this many seconds to one that starts now. The new one may be on
    /// another instrument. Most instruments let their notes overlap and ignore it.
    fn give_way(&mut self, _seconds: f32) {}

    /// Adds the next `out.left.len()` samples to `out`.
    ///
    /// The length varies up to one block, because blocks are split where events happen.
    fn render(&mut self, profile: &Profile, music: &Music, out: StereoMut<'_>);

    /// Whether every note has faded, so that an outgoing instrument can be removed.
    fn is_silent(&self) -> bool;

    /// How far the sends to the short echoes are open, from 0 to 1: that to the steady one and that
    /// to the ping-pong one. An instrument with several sounds can echo some of them only.
    fn short_echoes(&self) -> [f32; 2] {
        [1.0; 2]
    }
}

/// How far a note opens the sends to the short echoes, from 0 to 1: that to the steady one and that to
/// the ping-pong one. None if it leaves them as they are.
#[must_use]
pub fn short_echoes(note: &Note) -> Option<[f32; 2]> {
    match note.element {
        Element::Percussion => drums::short_echoes_of(note.pitch),
        _ => Some([1.0; 2]),
    }
}

/// The voice that is missed least when another note needs its place.
fn quietest<'a, V>(
    voices: impl Iterator<Item = &'a mut V>,
    energy: impl Fn(&V) -> f32,
) -> Option<&'a mut V> {
    voices.min_by(|a, b| energy(a).total_cmp(&energy(b)))
}

/// What an instrument is made of.
#[derive(Debug)]
pub struct Definition {
    /// The element it plays.
    pub element: Element,
    /// Its settings.
    pub profile: Profile,
    /// How far they move by themselves.
    pub drift: Drift,
    /// The effects on its track, in order.
    pub effects: &'static [SlotSettings],
}

/// Names an instrument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum InstrumentId {
    /// Noise that gets weaker towards the top.
    Brown,
    /// Noise with a hint of the chord.
    Airy,
    /// Noise so narrow that it rings on the notes of the chord.
    Glassy,
    /// A drone with few harmonics, like soft organ pipes.
    SlowOrgan,
    /// A drone with many gentle harmonics, like a harmonium.
    SoftReed,
    /// Pads from a dark sawtooth that opens slowly.
    WarmAnalogue,
    /// Pads with few, sparse partials, like bars played with a bow.
    BowedMetal,
    /// A bass for long notes with a soft body.
    Round,
    /// A bass for plucked patterns.
    Rubber,
    /// A bass for long notes that is nearly a sine.
    Sub,
    /// Struck glass bowls.
    SmallGlass,
    /// Small cast bells.
    Bronze,
    /// A dark, plucked string.
    SoftPluck,
    /// A sine that glides from note to note.
    GlidingSine,
    /// Felt mallets on a large drum, muted wood and a slow brush.
    FeltDrums,
    /// Fingers on a small drum, and a quicker brush.
    HandDrums,
    /// A soft kick and ticks of paper, all without a pitch.
    PaperDrums,
    /// A soft kick and a small block of wood.
    WoodDrums,
    /// The slow organ, whose stops come and go.
    BreathingOrgan,
    /// The soft reed, which comes and goes in the same way.
    BreathingReed,
    /// A bass from a sawtooth behind a filter that closes softly.
    Velvet,
    /// A bass from a pulse that slowly gets wider and narrower.
    Reedy,
    /// A dark sawtooth that glides from note to note.
    GlidingString,
    /// A soft string that is plucked slowly and rings on.
    LongPluck,
    /// The long pluck as a single tone, which carries a phrase from note to note.
    SinePluck,
    /// A bass from a dark sawtooth that closes slowly.
    SlowAnalogue,
    /// A quiet piano with felt on its strings.
    FeltPiano,
    /// A plucked double bass.
    Upright,
    /// A double bass plucked with the soft side of the finger, which keeps in the background.
    SoftUpright,
    /// Pads like those of an old string machine.
    SoftStrings,
    /// Pads of flutes with a little breath.
    BreathFlutes,
    /// A drone from a bowl that is rubbed along its rim, almost a sine.
    RubbedBowl,
    /// A vibraphone with soft mallets.
    SoftVibes,
    /// A struck metal bowl that rings for long.
    SingingBowl,
    /// A bass string muted by the palm, short and round.
    Palmed,
    /// A drone from a stopped organ pipe, with odd harmonics only.
    HollowPipe,
    /// An electric piano.
    SoftTines,
    /// Noise as tones of a wind harp, which take turns.
    Aeolian,
    /// Plucked metal tongues.
    ThumbPiano,
    /// A round bass for long notes that gets darker as it fades.
    WarmSub,
    /// The low end of an electric piano, for plucked patterns.
    LowTines,
    /// A bass for long notes from a square wave.
    Hollow,
    /// Dark air, as from another room, that shifts like wind.
    NightAir,
    /// Noise as a thin, soft shimmer.
    Frost,
    /// A drone with breath around it, like that of a bottle.
    BlownBottle,
    /// A drone from a string whose overtones come forward one after the other.
    HummingString,
    /// Pads like clarinets from afar.
    HollowWood,
    /// The rim of a glass, which swells softly.
    RubbedGlass,
    /// Short, warm bars of wood.
    Rosewood,
    /// A string plucked in its middle, with odd harmonics only.
    HollowHarp,
    /// A clarinet that glides from note to note.
    HollowGlide,
    /// Noise that changes its color slowly, like wind far away.
    FarWind,
    /// A frame drum played with the fingers.
    SkinDrums,
    /// An old drum machine, as if through a wall.
    SoftMachine,
    /// Pads from a pulse wave whose width drifts.
    DriftingPulse,
    /// Pads like soft horns from afar.
    DistantHorns,
    /// An electric piano whose tines swing in front of pickups.
    ElectricPiano,
    /// An upright piano with a strip of felt in front of its strings, heard from close by.
    FeltUpright,
    /// A grand piano, played softly.
    GrandPiano,
}

/// The frequencies of the partials of a piano note, from the lowest.
#[cfg(any(test, feature = "test-sound"))]
#[must_use]
pub fn piano_partials(id: InstrumentId, key: u8, music: &Music) -> Vec<f64> {
    piano::partials(crate::harmony::Pitch(key), &id.definition().profile, music)
}

impl InstrumentId {
    /// Every instrument.
    pub const ALL: [Self; 59] = [
        Self::Brown,
        Self::Airy,
        Self::Glassy,
        Self::SlowOrgan,
        Self::SoftReed,
        Self::WarmAnalogue,
        Self::BowedMetal,
        Self::Round,
        Self::Rubber,
        Self::Sub,
        Self::SmallGlass,
        Self::Bronze,
        Self::SoftPluck,
        Self::GlidingSine,
        Self::FeltDrums,
        Self::HandDrums,
        Self::PaperDrums,
        Self::WoodDrums,
        Self::BreathingOrgan,
        Self::BreathingReed,
        Self::Velvet,
        Self::Reedy,
        Self::GlidingString,
        Self::LongPluck,
        Self::SinePluck,
        Self::SlowAnalogue,
        Self::FeltPiano,
        Self::Upright,
        Self::SoftUpright,
        Self::SoftStrings,
        Self::BreathFlutes,
        Self::RubbedBowl,
        Self::SoftVibes,
        Self::SingingBowl,
        Self::Palmed,
        Self::HollowPipe,
        Self::SoftTines,
        Self::Aeolian,
        Self::ThumbPiano,
        Self::WarmSub,
        Self::LowTines,
        Self::Hollow,
        Self::NightAir,
        Self::Frost,
        Self::BlownBottle,
        Self::HummingString,
        Self::HollowWood,
        Self::RubbedGlass,
        Self::Rosewood,
        Self::HollowHarp,
        Self::HollowGlide,
        Self::FarWind,
        Self::SkinDrums,
        Self::SoftMachine,
        Self::DriftingPulse,
        Self::DistantHorns,
        Self::ElectricPiano,
        Self::FeltUpright,
        Self::GrandPiano,
    ];

    /// What the instrument is made of.
    #[must_use]
    pub const fn definition(self) -> &'static Definition {
        match self {
            Self::Brown => &noise::BROWN,
            Self::Airy => &tuned_noise::AIRY,
            Self::Glassy => &tuned_noise::GLASSY,
            Self::SlowOrgan => &drone::SLOW_ORGAN,
            Self::SoftReed => &drone::SOFT_REED,
            Self::WarmAnalogue => &pads::WARM_ANALOGUE,
            Self::BowedMetal => &pads::BOWED_METAL,
            Self::Round => &bass::ROUND,
            Self::Rubber => &bass::RUBBER,
            Self::Sub => &bass::SUB,
            Self::SmallGlass => &bells::SMALL_GLASS,
            Self::Bronze => &bells::BRONZE,
            Self::SoftPluck => &leads::SOFT_PLUCK,
            Self::GlidingSine => &leads::GLIDING_SINE,
            Self::FeltDrums => &drums::FELT_DRUMS,
            Self::HandDrums => &drums::HAND_DRUMS,
            Self::PaperDrums => &drums::PAPER_DRUMS,
            Self::WoodDrums => &drums::WOOD_DRUMS,
            Self::BreathingOrgan => &drone::BREATHING_ORGAN,
            Self::BreathingReed => &drone::BREATHING_REED,
            Self::Velvet => &bass::VELVET,
            Self::Reedy => &bass::REEDY,
            Self::GlidingString => &leads::GLIDING_STRING,
            Self::LongPluck => &leads::LONG_PLUCK,
            Self::SinePluck => &leads::SINE_PLUCK,
            Self::SlowAnalogue => &bass::SLOW_ANALOGUE,
            Self::FeltPiano => &leads::FELT_PIANO,
            Self::Upright => &bass::UPRIGHT,
            Self::SoftUpright => &bass::SOFT_UPRIGHT,
            Self::SoftStrings => &pads::SOFT_STRINGS,
            Self::BreathFlutes => &pads::BREATH_FLUTES,
            Self::RubbedBowl => &drone::RUBBED_BOWL,
            Self::SoftVibes => &bells::SOFT_VIBES,
            Self::SingingBowl => &bells::SINGING_BOWL,
            Self::Palmed => &bass::PALMED,
            Self::HollowPipe => &drone::HOLLOW_PIPE,
            Self::SoftTines => &leads::SOFT_TINES,
            Self::Aeolian => &tuned_noise::AEOLIAN,
            Self::ThumbPiano => &leads::THUMB_PIANO,
            Self::WarmSub => &bass::WARM_SUB,
            Self::LowTines => &bass::LOW_TINES,
            Self::Hollow => &bass::HOLLOW,
            Self::NightAir => &tuned_noise::NIGHT_AIR,
            Self::Frost => &tuned_noise::FROST,
            Self::BlownBottle => &drone::BLOWN_BOTTLE,
            Self::HummingString => &drone::HUMMING_STRING,
            Self::HollowWood => &pads::HOLLOW_WOOD,
            Self::RubbedGlass => &bells::RUBBED_GLASS,
            Self::Rosewood => &bells::ROSEWOOD,
            Self::HollowHarp => &leads::HOLLOW_HARP,
            Self::HollowGlide => &leads::HOLLOW_GLIDE,
            Self::FarWind => &noise::FAR_WIND,
            Self::SkinDrums => &drums::SKIN_DRUMS,
            Self::SoftMachine => &drums::SOFT_MACHINE,
            Self::DriftingPulse => &pads::DRIFTING_PULSE,
            Self::DistantHorns => &pads::DISTANT_HORNS,
            Self::ElectricPiano => &electric_piano::ELECTRIC_PIANO,
            Self::FeltUpright => &leads::FELT_UPRIGHT,
            Self::GrandPiano => &leads::GRAND_PIANO,
        }
    }

    /// When a note that is held from `start` to `end` has faded, as far as other notes and the
    /// harmony are concerned. A struck one rings on whatever its end.
    #[must_use]
    pub fn faded(self, start: SampleTime, end: SampleTime) -> SampleTime {
        let profile = &self.definition().profile;
        let after = |time: SampleTime, seconds: f32| time + (seconds * SAMPLE_RATE as f32) as u64;
        match self.build() {
            AnyInstrument::Struck(_) | AnyInstrument::Piano(_) => {
                end.max(after(start, struck::ring_time(profile)))
            }
            _ => after(end, profile.release),
        }
    }

    /// Whether one of the two can turn into the other while it plays: both work the same way, both
    /// hold their notes or neither does, and a partial that they share goes on while others give
    /// way to each other. A gliding tone may also come to hold its notes, because only the style of
    /// a bass depends on that. A kit cannot, because there is nothing between a drum and another
    /// one.
    #[must_use]
    pub fn resembles(self, other: Self) -> bool {
        let [a, b] = [self, other].map(Self::definition);
        let method = self.build();
        let same_method = discriminant(&method) == discriminant(&other.build());
        let mut partials = a.profile.partials.iter().zip(&b.profile.partials);
        let share_one =
            partials.any(|(a, b)| a.is_heard() && b.is_heard() && same_ratio(a.ratio, b.ratio));
        same_method
            && a.element == b.element
            && a.element != Element::Percussion
            // The two kinds of tuned noise can sound together.
            && (share_one || matches!(method, AnyInstrument::TunedNoise(_)))
            && ((a.profile.sustain > 0.0) == (b.profile.sustain > 0.0)
                || matches!(method, AnyInstrument::Gliding(_)))
            && a.effects == b.effects
    }

    /// Whether the change from one of the two to the other is a small one: it
    /// [`resembles`](Self::resembles) the other, or there is a bridge between them.
    #[must_use]
    pub fn leads_to(self, other: Self) -> bool {
        self.resembles(other)
            || BRIDGES
                .iter()
                .any(|&[a, b]| [[a, b], [b, a]].contains(&[self, other]))
    }

    /// Creates the instrument, silent.
    #[must_use]
    pub fn build(self) -> AnyInstrument {
        match self {
            Self::Brown | Self::FarWind => AnyInstrument::Noise(Noise::default()),
            Self::Airy | Self::Glassy | Self::Aeolian | Self::NightAir | Self::Frost => {
                AnyInstrument::TunedNoise(TunedNoise::default())
            }
            Self::SlowOrgan
            | Self::SoftReed
            | Self::WarmAnalogue
            | Self::BowedMetal
            | Self::Round
            | Self::Rubber
            | Self::Sub
            | Self::BreathingOrgan
            | Self::BreathingReed
            | Self::SlowAnalogue
            | Self::Upright
            | Self::SoftUpright
            | Self::SoftStrings
            | Self::BreathFlutes
            | Self::RubbedBowl
            | Self::Palmed
            | Self::HollowPipe
            | Self::WarmSub
            | Self::LowTines
            | Self::Hollow
            | Self::BlownBottle
            | Self::HummingString
            | Self::HollowWood
            | Self::DriftingPulse
            | Self::DistantHorns => AnyInstrument::Harmonic(Harmonic::default()),
            Self::SmallGlass
            | Self::Bronze
            | Self::SoftPluck
            | Self::LongPluck
            | Self::FeltPiano
            | Self::SoftVibes
            | Self::SingingBowl
            | Self::SoftTines
            | Self::ThumbPiano
            | Self::RubbedGlass
            | Self::Rosewood
            | Self::HollowHarp
            | Self::ElectricPiano => AnyInstrument::Struck(Struck::default()),
            Self::GlidingSine | Self::SinePluck => AnyInstrument::Gliding(Gliding::default()),
            Self::Velvet | Self::Reedy => AnyInstrument::Subtractive(Subtractive::polyphonic()),
            Self::GlidingString | Self::HollowGlide => {
                AnyInstrument::Subtractive(Subtractive::gliding())
            }
            Self::FeltDrums
            | Self::HandDrums
            | Self::PaperDrums
            | Self::WoodDrums
            | Self::SkinDrums
            | Self::SoftMachine => AnyInstrument::Drums(Drums::default()),
            Self::FeltUpright | Self::GrandPiano => AnyInstrument::Piano(Piano::default()),
        }
    }
}

/// Any synthesis method, in a form that can be serialized.
///
/// Its state is in place, so that a track can start without allocating memory.
#[allow(
    clippy::large_enum_variant,
    reason = "there are only a few, and most are the largest"
)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AnyInstrument {
    /// Noise that covers the whole range.
    Noise(Noise),
    /// Noise around the notes of the chord.
    TunedNoise(TunedNoise),
    /// Held sounds made of sines.
    Harmonic(Harmonic),
    /// Sounds that ring on after a strike.
    Struck(Struck),
    /// One tone that glides from note to note.
    Gliding(Gliding),
    /// Struck drums and a brush.
    Drums(Drums),
    /// Waveforms behind a filter that moves.
    Subtractive(Subtractive),
    /// Strings that hammers strike.
    Piano(Piano),
}

impl AnyInstrument {
    /// The instrument inside.
    #[must_use]
    pub fn get(&self) -> &dyn Instrument {
        match self {
            Self::Noise(noise) => noise,
            Self::TunedNoise(noise) => noise,
            Self::Harmonic(harmonic) => harmonic,
            Self::Struck(struck) => struck,
            Self::Gliding(gliding) => gliding,
            Self::Drums(drums) => drums,
            Self::Subtractive(subtractive) => subtractive,
            Self::Piano(piano) => piano,
        }
    }

    /// The instrument inside, for playing.
    pub fn get_mut(&mut self) -> &mut dyn Instrument {
        match self {
            Self::Noise(noise) => noise,
            Self::TunedNoise(noise) => noise,
            Self::Harmonic(harmonic) => harmonic,
            Self::Struck(struck) => struck,
            Self::Gliding(gliding) => gliding,
            Self::Drums(drums) => drums,
            Self::Subtractive(subtractive) => subtractive,
            Self::Piano(piano) => piano,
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

    /// Whether the set holds this instrument.
    #[must_use]
    pub const fn contains(self, id: InstrumentId) -> bool {
        self.0 & (1 << id as u64) != 0
    }

    /// The instruments that are also in `other`.
    #[must_use]
    pub const fn common(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// The set without this instrument.
    #[must_use]
    pub const fn without(self, id: InstrumentId) -> Self {
        Self(self.0 & !(1 << id as u64))
    }

    /// The instruments in the set, always in the same order.
    pub fn iter(self) -> impl Iterator<Item = InstrumentId> {
        InstrumentId::ALL
            .into_iter()
            .filter(move |&id| self.contains(id))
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

#[cfg(test)]
mod tests {
    use std::{array, sync::OnceLock};

    use super::{testing::Player, *};
    use crate::{
        audio::{BLOCK, Rate, SAMPLE_RATE, StereoBlock},
        harmony::Pitch,
        test_sound::{Recording, each, level_at, spectrum},
    };

    /// Whether an instrument plays an element that holds its notes until they are released.
    fn is_held(id: InstrumentId) -> bool {
        !matches!(
            id.definition().element,
            Element::Bells | Element::Leads | Element::Percussion
        )
    }

    /// Whether its notes keep a level until they are released.
    fn is_steady(id: InstrumentId) -> bool {
        let is_struck = matches!(
            id.build(),
            AnyInstrument::Struck(_) | AnyInstrument::Piano(_) | AnyInstrument::Drums(_)
        );
        !is_struck && id.definition().profile.sustain > 0.0
    }

    fn every(is_meant: fn(InstrumentId) -> bool) -> impl Iterator<Item = InstrumentId> {
        InstrumentId::ALL
            .into_iter()
            .filter(move |&id| is_meant(id))
    }

    /// Whether it is noise in bands so wide that its level is a little uneven.
    fn is_air(id: InstrumentId) -> bool {
        let is_wide = || id.definition().profile.partials[0].is_heard();
        match id.definition().element {
            Element::Noise => true,
            Element::TunedNoise => is_wide(),
            _ => false,
        }
    }

    /// Seconds after its release in which every held note must be silent.
    const TAIL: f32 = 25.0;

    /// Notes that the composer lets this element hold together.
    const fn chord(element: Element) -> &'static [u8] {
        match element {
            Element::Pads => &[53, 57, 60, 64],
            Element::Drone => &[50, 57],
            Element::Bells => &[69, 74],
            Element::Leads => &[69],
            _ => &[38],
        }
    }

    /// A player that starts a typical chord.
    fn playing(id: InstrumentId) -> Player {
        let mut player = Player::new(id);
        for &pitch in chord(id.definition().element) {
            player.press(pitch);
        }
        player
    }

    #[test]
    fn list_of_all_instruments_is_complete() {
        // An instrument is stored as its position in the enum.
        let read = |position| postcard::from_bytes(&[position]).ok();
        let every: Vec<InstrumentId> = (0..).map_while(read).collect();
        assert_eq!(every, InstrumentId::ALL);
    }

    #[test]
    fn drift_stays_where_settings_make_sense() {
        for id in InstrumentId::ALL {
            let Definition { profile, drift, .. } = id.definition();
            // Beyond 1 a swell would turn its partial upside down, and below 0 make it louder.
            assert!(profile.motion + drift.motion <= 1.0, "{id:?}");
            assert!(profile.motion >= drift.motion, "{id:?}");
            // Below zero the filter would be open on the first beat, where the bass comes in.
            assert!(profile.tide >= drift.tide, "{id:?}");
        }
    }

    #[test]
    fn notes_that_fade_are_as_loud_as_others_of_their_kind() {
        let fading = InstrumentId::ALL.into_iter().filter(|&id| {
            let element = id.definition().element;
            matches!(element, Element::Bells | Element::Leads)
                || element == Element::Bass && !is_steady(id)
        });
        each(fading, |id| {
            const PHRASE: [u8; 6] = [69, 72, 77, 74, 69, 72];
            let is_struck = matches!(
                id.build(),
                AnyInstrument::Struck(_) | AnyInstrument::Piano(_)
            );
            // Shorter notes have to be stronger to seem as loud. Gliding ones last the longest.
            let (usual, pitches, pause) = match id.definition().element {
                Element::Bass => (-19.7, [38, 45, 33, 38, 41, 36], 1.0),
                Element::Bells => (-16.5, [69, 74, 77, 65, 76, 81], 4.5),
                _ if is_struck => (-19.2, PHRASE, 1.0),
                _ => (-21.5, PHRASE, 2.0),
            };
            let definition = id.definition();
            let [as_it_is, low, high] = [0.0, -1.0, 1.0].map(|place| {
                let mut player = Player::new(id);
                player.profile = definition.profile.drifted(&definition.drift, |_, _| place);
                let heard = pitches.iter().fold(Recording::default(), |heard, &pitch| {
                    player.press(pitch);
                    heard.then(player.play(pause))
                });
                heard.loudest() - usual
            });
            println!("{id:?}: {as_it_is:+.1} dB, with its drift {low:+.1} and {high:+.1}");
            // A plain companion tone starts in step with its partial and adds to the strike. Those of
            // unison do not, which takes 0.4 dB from the loudest moment and nothing from the whole.
            let limit = 1.0 + 0.4 * definition.profile.unison.amount;
            // The owner finds these too loud when they are just as loud as others.
            let meant = match id {
                InstrumentId::SingingBowl | InstrumentId::HollowGlide => -1.0,
                _ => 0.0,
            };
            assert!((as_it_is - meant).abs() < limit, "{id:?}: {as_it_is} dB");
            // The attack of a note that fades by itself also decides how loud it gets.
            for drifted in [low, high] {
                let louder = drifted - as_it_is;
                assert!(louder.abs() < 1.2, "{id:?}: {louder} dB");
            }
        });
    }

    #[test]
    fn only_alike_instruments_turn_into_each_other() {
        use InstrumentId::{
            FeltUpright, GlidingSine, GlidingString, GrandPiano, HollowGlide, Reedy, SinePluck,
            Velvet,
        };
        // Those of other elements are all alike, but not one kit is like another.
        let kind = |id: InstrumentId| {
            let is_plucked = id.definition().element == Element::Bass && !is_steady(id);
            match id {
                GlidingSine | SinePluck => 1,
                GlidingString | HollowGlide => 2,
                Velvet | Reedy => 3,
                FeltUpright | GrandPiano => 5,
                _ if is_plucked => 4,
                _ => 0,
            }
        };
        for a in InstrumentId::ALL {
            let element = a.definition().element;
            for b in InstrumentSet::all_for(element).without(a).iter() {
                let alike = element != Element::Percussion && kind(a) == kind(b);
                assert_eq!(a.resembles(b), alike, "{a:?} {b:?}");
            }
        }
    }

    /// Every pair of instruments that can turn into each other.
    fn morphs() -> impl Iterator<Item = [InstrumentId; 2]> {
        let pairs = InstrumentId::ALL
            .into_iter()
            .flat_map(|a| InstrumentId::ALL.map(|b| [a, b]));
        pairs.filter(|&[a, b]| (a as u8) < b as u8 && a.resembles(b))
    }

    /// A profile in which nothing moves by itself, so that only the way to another one counts.
    fn still(id: InstrumentId) -> Profile {
        let profile = id.definition().profile;
        Profile {
            motion: 0.0,
            tide: 0.0,
            gusts: 0.0,
            waves: Waves {
                movement: 0.0,
                ..profile.waves
            },
            ..profile
        }
    }

    /// How loud the ear finds each third of an octave from 40 Hz, about.
    fn colors(heard: &Recording) -> [f64; 30] {
        const LENGTH: usize = 1 << 14;
        let mut powers = [0.0; 30];
        for part in heard.left.as_chunks::<LENGTH>().0.iter().step_by(4) {
            for (bin, power) in spectrum(part).into_iter().enumerate() {
                let hertz = bin as f64 * f64::from(SAMPLE_RATE) / LENGTH as f64;
                let third = ((hertz / 40.0).log2() * 3.0).floor();
                if (0.0..30.0).contains(&third) {
                    powers[third as usize] += power;
                }
            }
        }
        powers.map(|power| power.powf(0.23))
    }

    /// How differently two sounds are colored, from 0 to 2.
    fn distance(a: &[f64; 30], b: &[f64; 30]) -> f64 {
        let apart: f64 = a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum();
        2.0 * apart / a.iter().chain(b).sum::<f64>()
    }

    /// What the ear notices about a held or a struck sound that does not change.
    struct Impression {
        loudness: f32,
        colors: [f64; 30],
        tremble: f64,
    }

    impl Impression {
        /// Of an instrument as it is with this profile.
        fn of(id: InstrumentId, profile: &Profile) -> Self {
            let mut player = Player::new(id);
            player.profile = *profile;
            for &pitch in chord(id.definition().element) {
                player.press(pitch);
            }
            if is_held(id) {
                player.play(profile.attack * 2.5);
            }
            // Noise takes longer to show its level.
            let is_noise = matches!(
                id.definition().element,
                Element::Noise | Element::TunedNoise
            );
            let heard = player.play(if is_noise { 60.0 } else { 11.0 });
            Self {
                loudness: heard.loudness(),
                colors: colors(&heard),
                tremble: heard.tremble(),
            }
        }
    }

    #[test]
    fn every_morph_is_even_from_end_to_end() {
        // An instrument is at the end of many ways.
        let ends = InstrumentId::ALL.map(|_| OnceLock::new());
        let end =
            |id: InstrumentId| ends[id as usize].get_or_init(|| Impression::of(id, &still(id)));
        each(morphs(), |[id, other]| {
            // Struck partials give way to each other one by one, which only smaller steps can follow.
            let steps = if is_held(id) { 4 } else { 8 };
            let [from, to] = [id, other].map(still);
            let between = (1..steps).map(|step| step as f32 / steps as f32);
            let between: Vec<_> = between
                .map(|progress| Impression::of(id, &from.blend(&to, progress)))
                .collect();
            let mut way = vec![end(id)];
            way.extend(&between);
            way.push(end(other));

            let loudness: Vec<_> = way.iter().map(|heard| heard.loudness).collect();
            let rise = (loudness[steps] - loudness[0]) / steps as f32;
            let uneven = (0..=steps).map(|step| loudness[0] + rise * step as f32 - loudness[step]);
            let uneven = uneven.fold(0.0, |most: f32, off| most.max(off.abs()));
            let apart = way
                .windows(2)
                .map(|pair| distance(&pair[0].colors, &pair[1].colors));
            let largest = apart.fold(0.0, f64::max);
            let whole = distance(&way[0].colors, &way[steps].colors);
            let tremble = way.iter().map(|heard| heard.tremble).fold(0.0, f64::max);
            println!(
                "{id:?} to {other:?}: {uneven:.1} dB off, {largest:.2} of {whole:.2} in one step, \
                 tremble {tremble:.3}"
            );
            assert!(uneven < 1.5, "{id:?} to {other:?}: {loudness:?}");
            // Breath or a band that comes from silence is noticed early, however evenly it grows.
            // Pairs that differ much may therefore take more than others in one step.
            assert!(largest < 0.4_f64.max(whole * 0.65), "{id:?} to {other:?}");
            let has_breath = from.air > 0.0 || to.air > 0.0;
            let limit = if has_breath { 0.03 } else { 0.025 };
            assert!(tremble < limit, "{id:?} to {other:?}");
        });
    }

    #[test]
    fn bells_differ_in_color_where_a_chord_has_no_third() {
        // The harmony then leaves few places for their upper partials, which it moves.
        let heard = InstrumentSet::all_for(Element::Bells).iter().map(|id| {
            let mut player = Player::new(id);
            let phrase = [69, 74, 77, 65, 76, 81].into_iter();
            let heard = phrase.fold(Recording::default(), |heard, pitch| {
                player.press(pitch);
                heard.then(player.play(2.0))
            });
            (id, colors(&heard))
        });
        let heard: Vec<_> = heard.collect();
        for (index, (a, of_a)) in heard.iter().enumerate() {
            for (b, of_b) in &heard[..index] {
                let apart = distance(of_a, of_b);
                println!("{a:?} and {b:?}: {apart:.2}");
                assert!(apart > 0.2, "{a:?} and {b:?}: {apart}");
            }
        }
    }

    #[test]
    fn two_sides_of_a_bridge_sound_nearly_the_same() {
        /// Seconds of each stretch that is compared, just enough for [`colors`], and how many follow
        /// a strike. By then a pluck is about 20 dB quieter.
        const STRETCH: f32 = 0.342;
        const STRETCHES: usize = 8;
        /// Up to E5. The highest leads fade a little differently.
        const HIGH: u8 = 76;
        for pair in BRIDGES {
            let pitches = match pair[0].definition().element {
                Element::Bass => [31, 35, 38, 43],
                _ => [60, 67, 76, 79],
            };
            for pitch in pitches {
                let [mut one, mut other] = pair.map(Player::new);
                one.press(pitch);
                other.press(pitch);
                let apart: f64 = (0..STRETCHES)
                    .map(|_| distance(&colors(&one.play(STRETCH)), &colors(&other.play(STRETCH))))
                    .sum();
                let apart = apart / STRETCHES as f64;
                println!("{pair:?} at {pitch}: {apart:.2}");
                let limit = if pitch > HIGH { 0.2 } else { 0.15 };
                assert!(apart < limit, "{pair:?} at {pitch}: {apart}");
            }
        }
    }

    #[test]
    fn note_held_through_a_morph_ends_like_one_that_starts_after_it() {
        const STEPS: usize = 700;
        let steady = morphs().filter(|&[a, b]| is_steady(a) && is_steady(b));
        each(steady, |[id, other]| {
            let [from, to] = [id, other].map(still);
            let mut player = playing(id);
            player.profile = from;
            player.play(from.attack * 2.5);
            let mut largest: f32 = 0.0;
            for step in 1..=STEPS {
                let before = player.profile.partials;
                player.profile = match step {
                    STEPS => to,
                    _ => from.blend(&to, step as f32 / STEPS as f32),
                };
                for (a, b) in before.iter().zip(&player.profile.partials) {
                    let is_same = same_ratio(a.ratio, b.ratio);
                    // One that gives way to another has to be silent by then.
                    let kept = if is_same { b.level } else { 0.0 };
                    largest = largest.max((a.level - kept).abs());
                }
                // The level of a note follows as slowly as the note decays, so it catches up later.
                player.play(0.01);
            }
            let mut fresh = playing(other);
            fresh.profile = to;
            fresh.music = player.music;
            let [along, fresh] = [&mut player, &mut fresh].map(|player| {
                player.play(to.attack * 2.5 + 5.0);
                player.play(10.0)
            });
            let louder = along.loudness() - fresh.loudness();
            println!("{id:?} to {other:?}: {louder:.2} dB, partials by {largest:.4} at once");
            assert!(louder.abs() < 0.5, "{id:?} to {other:?}: {louder} dB");
            assert!(largest < 0.01, "{id:?} to {other:?} clicks");
        });
    }

    /// How far the loudness of a minute usually moves within five seconds, in decibels.
    fn movement(heard: &Recording) -> f32 {
        const MOMENT: f32 = 0.4;
        let mut ranges: [f32; 12] = array::from_fn(|stretch| {
            let start = stretch as f32 * 5.0;
            let moments = (0..12).map(|moment| {
                let start = start + moment as f32 * MOMENT;
                heard.between(start, start + MOMENT).loudness()
            });
            let (quietest, loudest) = moments.fold((f32::MAX, f32::MIN), |(low, high), moment| {
                (low.min(moment), high.max(moment))
            });
            loudest - quietest
        });
        ranges.sort_by(f32::total_cmp);
        ranges[ranges.len() / 2]
    }

    #[test]
    fn held_notes_are_equally_loud_and_as_steady_on_one_speaker() {
        each(every(is_held).filter(|&id| is_steady(id)), |id| {
            let definition = id.definition();
            let [usual, low, high] = [0.0, -1.0, 1.0].map(|place| {
                let mut player = playing(id);
                player.profile = definition.profile.drifted(&definition.drift, |_, _| place);
                player.play(player.profile.attack * 2.5);
                player.play(60.0)
            });
            let tremble = [&usual, &low, &high].map(Recording::tremble);
            let tremble = tremble.into_iter().fold(0.0, f64::max);
            let [both, one] = [&usual, &usual.mono()].map(movement);
            let [usual, low, high] = [usual, low, high].map(|heard| heard.loudness());
            println!(
                "{id:?}: {usual:.1} LUFS, with its drift {:+.1} and {:+.1}, tremble {tremble:.3}, \
                 moves by {both:.1} dB on two speakers and {one:.1} on one",
                low - usual,
                high - usual
            );
            assert!((-24.5..-21.5).contains(&usual), "{id:?}: {usual} LUFS");
            for loudness in [low, high] {
                let louder = loudness - usual;
                assert!(louder.abs() < 1.2, "{id:?}: {louder} dB");
            }
            assert!(tremble < 0.03, "{id:?}: {tremble}");
            // The two sides of noise differ by chance, so one speaker shows more of its waves.
            if matches!(definition.element, Element::Pads | Element::Drone) {
                assert!(one < both + 1.0, "{id:?}: {both} {one}");
            }
        });
    }

    #[test]
    fn notes_fade_in_and_out_and_leave_silence() {
        each(every(is_held), |id| {
            let mut player = playing(id);
            let Profile {
                attack, release, ..
            } = player.profile;
            let start = player.play(attack * 0.05).peak();
            let full = player.play(attack * 2.0).peak();
            assert!(start < full * 0.2, "{id:?} starts at {start} of {full}");
            assert!(!player.is_silent(), "{id:?}");
            for &pitch in chord(id.definition().element) {
                player.release(pitch);
            }
            player.play(release);
            let tail = player.play(0.1).peak();
            assert!(tail < full * 0.05, "{id:?} still at {tail} of {full}");
            // An export waits for silence.
            player.play(TAIL - release);
            assert!(player.is_silent(), "{id:?} still sounds after {TAIL} s");
            assert!(player.play(0.1).peak() <= 0.0, "{id:?}");
        });
    }

    #[test]
    fn tones_never_tremble() {
        // Air is steady enough as a whole, which another test checks.
        each(every(is_steady).filter(|&id| !is_air(id)), |id| {
            let mut player = Player::new(id);
            player.press(57);
            player.play(player.profile.attack * 2.5);
            // Breath moves a little by chance, which evens out in a longer stretch.
            let has_breath = player.profile.air > 0.0;
            let (seconds, limit) = if has_breath {
                (60.0, 0.03)
            } else {
                (20.0, 0.02)
            };
            let depth = player.play(seconds).tremble();
            println!("{id:?}: {depth:.3}");
            assert!(depth < limit, "{id:?}: {depth}");
        });
    }

    #[test]
    fn upper_harmonics_of_a_chord_do_not_flutter() {
        // Harmonics of different notes that nearly meet, as those of a fifth do, beat against each
        // other. High notes and an open filter bring that out.
        let chords = every(is_held).flat_map(|id| {
            let chords: &[&[u8]] = match id.definition().element {
                Element::Pads => &[&[50, 55, 64, 69], &[50, 59, 64, 69]],
                Element::Drone => &[&[59, 66]],
                _ => &[],
            };
            chords.iter().map(move |chord| (id, *chord))
        });
        each(chords, |(id, chord)| {
            let mut player = Player::new(id);
            player.profile.brightness = 0.8;
            for &pitch in chord {
                player.press(pitch);
            }
            player.play(player.profile.attack * 2.5);
            let depth = player.play(20.0).flutter();
            println!("{id:?} {chord:?}: {depth:.3}");
            assert!(depth < 0.03, "{id:?} {chord:?}: {depth}");
        });
    }

    #[test]
    fn repeated_note_goes_on_in_step_with_the_one_that_gives_way_to_it() {
        /// Where the second note starts depends on how long the first one has lasted, or on the name
        /// of the note.
        const TAKES: u32 = 12;
        // One for each method whose notes give way.
        each([InstrumentId::Round, InstrumentId::Velvet], |id| {
            for take in 0..TAKES {
                let mut player = Player::new(id);
                // The level stays the same, but for what the two do to each other.
                player.profile.sustain = 1.0;
                player.profile.sweep = 0.0;
                player.press(38);
                player.play(3.0 + 0.017 * take as f32);
                let hertz = player.music.frequency(Pitch(38));
                let steady = player.play(0.5).amplitude(hertz);
                player.take = 1 + take;
                let attack = player.profile.attack;
                player.instrument.get_mut().give_way(attack);
                player.press(38);
                let levels = [0; 20].map(|_| player.play(0.05).amplitude(hertz) / steady);
                let [lowest, highest] = [f32::min, f32::max].map(|pick| {
                    let level = levels.into_iter().fold(levels[0], pick);
                    20.0 * level.log10()
                });
                let what = format!("{id:?} {take}: {lowest:.1} to {highest:.1} dB");
                println!("{what}");
                // Out of step, some of them would fall by 6 to 9 dB.
                assert!(lowest > -1.0 && highest < 4.0, "{what}");
            }
        });
    }

    #[test]
    fn restored_instrument_continues_exactly_and_is_small() {
        // Halfway to another one, a noise plays both of its kinds of bands.
        let halfway = InstrumentId::ALL.into_iter().filter_map(|id| {
            let others = InstrumentSet::all_for(id.definition().element).without(id);
            let other = others.iter().find(|&other| id.resembles(other))?;
            Some([id, other])
        });
        let every = InstrumentId::ALL.map(|id| [id, id]);
        each(every.into_iter().chain(halfway), |[id, other]| {
            let [from, to] = [id, other].map(|id| &id.definition().profile);
            let mut profile = from.blend(to, 0.5);
            // Every instrument that can have breath then has some.
            profile.air = 0.5;
            let mut player = playing(id);
            player.profile = profile;
            player.play(player.profile.attack);
            let bytes = postcard::to_allocvec(&player.instrument).expect("it can be written");
            assert!(bytes.len() < 20_000, "{id:?}: {} bytes", bytes.len());
            let mut restored = playing(id);
            restored.profile = profile;
            restored.instrument = postcard::from_bytes(&bytes).expect("it can be read");
            restored.music = player.music;
            let (original, restored) = (player.play(1.0), restored.play(1.0));
            assert!(original.left == restored.left, "{id:?}");
            assert!(original.right == restored.right, "{id:?}");
        });
    }

    #[test]
    fn extreme_settings_stay_bounded() {
        each(InstrumentId::ALL, |id| {
            for brightness in [0.0, 1.0] {
                let mut player = Player::new(id);
                player.profile.brightness = brightness;
                for round in 0..3 {
                    // More notes than voices, from the bottom to the top of the keyboard.
                    for pitch in (0..127).step_by(9) {
                        player.press(pitch);
                    }
                    let peak = player.play(2.0).peak();
                    assert!(peak < 2.5, "{id:?}, round {round}: {peak}");
                }
            }
        });
    }

    #[test]
    fn nothing_allocates_while_playing() {
        for id in InstrumentId::ALL {
            let mut player = playing(id);
            let mut block = StereoBlock::SILENCE;
            let allocations = allocation_counter::measure(|| {
                player.press(60);
                let instrument = player.instrument.get_mut();
                instrument.render(
                    &player.profile,
                    &player.music,
                    block.slice_mut(0..BLOCK, BLOCK),
                );
                player.release(60);
            });
            assert_eq!(allocations.count_total, 0, "{id:?}");
        }
    }

    /// Power in the octaves from 44 Hz up to 11 kHz that the rate has room for, in decibels.
    fn octaves(id: InstrumentId, rate: Rate) -> Vec<f64> {
        let mut player = Player::new(id).at_rate(rate);
        // A burst of noise is too uneven to compare.
        player.profile.finger = 0.0;
        let mut heard = Recording::default();
        let element = id.definition().element;
        // Noise takes longer to show its level.
        let seconds = if element == Element::Noise { 30.0 } else { 3.0 };
        for _ in 0..4 {
            for &pitch in chord(element) {
                player.press(pitch);
            }
            heard = heard.then(player.play(seconds));
        }
        // They last equally long at every rate, so that they cut the notes in the same places.
        let part = (1 << 15) * rate.hertz() as usize / SAMPLE_RATE as usize;
        let mut power = vec![0.0; part / 2];
        for samples in heard.left.chunks_exact(part) {
            for (sum, bin) in power.iter_mut().zip(spectrum(samples)) {
                *sum += bin / (part * part) as f64;
            }
        }
        let octaves = (0..8).map(|octave| 30 << octave..60 << octave);
        let heard = octaves.take_while(|bins| bins.end < part * 2 / 5);
        heard
            .map(|bins| 10.0 * power[bins].iter().sum::<f64>().log10())
            .collect()
    }

    #[test]
    fn instruments_sound_the_same_at_every_rate() {
        use InstrumentId::{PaperDrums, SkinDrums, SoftMachine};
        // Thin bands of noise and short bursts of it, like the tap of some kits, are too uneven to
        // compare. What the rate does to them is tested where the noise and the bands are made, and
        // with the drums.
        let is_even = |id: InstrumentId| {
            let Definition {
                element, profile, ..
            } = id.definition();
            let is_burst = matches!(id, PaperDrums | SkinDrums | SoftMachine);
            *element != Element::TunedNoise && profile.air <= 0.0 && !is_burst
        };
        each(every(is_even), |id| {
            let usual = octaves(id, Rate::CLOCK);
            let loudest = usual.iter().copied().fold(f64::MIN, f64::max);
            // At these, the parts are powers of two.
            for rate in [12_000, 192_000].map(|hertz| Rate::new(hertz).expect("in the range")) {
                for (octave, (heard, usual)) in octaves(id, rate).iter().zip(&usual).enumerate() {
                    let is_heard = *usual > loudest - 40.0;
                    assert!(
                        !is_heard || (heard - usual).abs() < 0.5,
                        "octave {octave} at {rate:?}: {heard} dB instead of {usual}"
                    );
                }
            }
        });
    }

    #[test]
    fn nothing_folds_back_at_the_lowest_rate() {
        let rate = Rate::new(Rate::LOWEST).expect("a rate in the range");
        // One for each method with overtones as high as the rate allows.
        for id in [
            InstrumentId::SlowOrgan,
            InstrumentId::SmallGlass,
            InstrumentId::Velvet,
        ] {
            let mut player = Player::new(id).at_rate(rate);
            player.profile.partials = [Partial::NONE; PARTIALS];
            for (partial, ratio) in player.profile.partials.iter_mut().zip([1.0, 2.0]) {
                *partial = Partial::steady(ratio, 1.0);
            }
            // The first overtone of this note is above half of the rate.
            player.press(96);
            let heard = player.play(1.0).left;
            let hertz = player.music.frequency(Pitch(96));
            // A sound of the usual rate is six times as fast.
            let level = |hertz| level_at(&heard, 6.0 * hertz);
            let folded = level(8_000.0 - 2.0 * hertz) - level(hertz);
            assert!(folded < -60.0, "{id:?}: {folded} dB");
        }
    }
}
