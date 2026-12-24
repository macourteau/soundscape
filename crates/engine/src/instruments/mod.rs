//! Instruments turn notes into sound.
//!
//! To add one: write its [`Definition`] and add it to [`InstrumentId`]. If no method here can make
//! its sound, also write a module with a type that implements [`Instrument`] and add that to
//! [`AnyInstrument`]. The compiler and a test point at every place that needs it.

mod bass;
mod bells;
mod drone;
mod drums;
mod gliding;
mod harmonic;
mod held_note;
mod leads;
mod noise;
mod pads;
mod profile;
mod struck;
mod subtractive;
#[cfg(test)]
mod testing;
mod tuned_noise;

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
use noise::Noise;
use profile::same_ratio;
pub use profile::{Drift, PARTIALS, Partial, Profile, Waves, harmonics};
use struck::Struck;
use subtractive::Subtractive;
use tuned_noise::TunedNoise;

/// Pairs of instruments that sound nearly the same although different methods make them. One hands
/// over to the other almost unnoticed, so this links two groups that turn into each other.
const BRIDGES: [[InstrumentId; 2]; 2] = [
    [InstrumentId::LongPluck, InstrumentId::SinePluck],
    [InstrumentId::SlowAnalogue, InstrumentId::Velvet],
];

/// Time in which one instrument turns into another that it resembles.
pub(crate) const MORPH: u64 = seconds(3 * 60);

/// A synthesis method that is playing.
///
/// All of its state must be serialized, because a snapshot copies it, except caches that can be
/// computed again. It must not allocate memory after it is created.
pub trait Instrument {
    /// Starts a note on the next sample rendered. [`Profile`] says what the note keeps of it.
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

    /// How far the sends to the short echoes are open, from 0 to 1: that to the steady one and that
    /// to the ping-pong one. An instrument with several sounds can echo some of them only.
    fn short_echoes(&self) -> [f32; 2] {
        [1.0; 2]
    }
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
}

impl InstrumentId {
    /// Every instrument.
    pub const ALL: [Self; 26] = [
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
        }
    }

    /// When a note that is held from `start` to `end` has faded, as far as other notes and the
    /// harmony are concerned. A struck one rings on whatever its end.
    pub(crate) fn faded(self, start: SampleTime, end: SampleTime) -> SampleTime {
        let profile = &self.definition().profile;
        let after = |time: SampleTime, seconds: f32| time + (seconds * SAMPLE_RATE as f32) as u64;
        match self.build() {
            AnyInstrument::Struck(_) => end.max(after(start, struck::ring_time(profile))),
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
            Self::Brown => AnyInstrument::Noise(Noise::default()),
            Self::Airy | Self::Glassy => AnyInstrument::TunedNoise(TunedNoise::default()),
            Self::SlowOrgan
            | Self::SoftReed
            | Self::WarmAnalogue
            | Self::BowedMetal
            | Self::Round
            | Self::Rubber
            | Self::Sub
            | Self::BreathingOrgan
            | Self::BreathingReed
            | Self::SlowAnalogue => AnyInstrument::Harmonic(Harmonic::default()),
            Self::SmallGlass | Self::Bronze | Self::SoftPluck | Self::LongPluck => {
                AnyInstrument::Struck(Struck::default())
            }
            Self::GlidingSine | Self::SinePluck => AnyInstrument::Gliding(Gliding::default()),
            Self::Velvet | Self::Reedy => AnyInstrument::Subtractive(Subtractive::polyphonic()),
            Self::GlidingString => AnyInstrument::Subtractive(Subtractive::gliding()),
            Self::FeltDrums | Self::HandDrums | Self::PaperDrums | Self::WoodDrums => {
                AnyInstrument::Drums(Drums::default())
            }
        }
    }
}

/// Any synthesis method, in a form a snapshot can hold.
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
    use std::array;

    use super::{testing::Player, *};
    use crate::{
        audio::{BLOCK, StereoBlock},
        test_sound::{Recording, spectrum},
    };

    /// The instruments that hold their notes until they are released.
    fn held() -> impl Iterator<Item = InstrumentId> {
        let struck = |element| {
            matches!(
                element,
                Element::Bells | Element::Leads | Element::Percussion
            )
        };
        let every = InstrumentId::ALL.into_iter();
        every.filter(move |id| !struck(id.definition().element))
    }

    /// Seconds after its release in which every held note must be silent.
    const TAIL: f32 = 25.0;

    /// Notes that the composer lets this element hold together.
    const fn chord(element: Element) -> &'static [u8] {
        match element {
            Element::Pads => &[53, 57, 60, 64],
            Element::Drone => &[50, 57],
            Element::Bells => &[69, 74],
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
        // A snapshot stores an instrument as its position in the enum.
        let read = |position| postcard::from_bytes(&[position]).ok();
        let every: Vec<InstrumentId> = (0..).map_while(read).collect();
        assert_eq!(every, InstrumentId::ALL);
    }

    #[test]
    fn plucked_basses_are_as_loud_as_held_instruments() {
        for id in held().filter(|id| id.definition().profile.sustain <= 0.0) {
            // Their notes fade by themselves, so they count from the start.
            assert_is_usual(id, playing(id).play(1.0).loudness());
        }
    }

    fn assert_is_usual(id: InstrumentId, loudness: f32) {
        assert!((-24.5..-21.5).contains(&loudness), "{id:?}: {loudness}");
    }

    #[test]
    fn only_alike_instruments_turn_into_each_other() {
        use InstrumentId::{
            Airy, BowedMetal, BreathingOrgan, BreathingReed, Bronze, Glassy, GlidingSine,
            LongPluck, Reedy, Round, SinePluck, SlowAnalogue, SlowOrgan, SmallGlass, SoftPluck,
            SoftReed, Sub, Velvet, WarmAnalogue,
        };
        let groups = [
            &[SlowOrgan, SoftReed, BreathingOrgan, BreathingReed][..],
            &[Airy, Glassy],
            &[WarmAnalogue, BowedMetal],
            &[Round, Sub, SlowAnalogue],
            &[SmallGlass, Bronze],
            &[Velvet, Reedy],
            &[SoftPluck, LongPluck],
            &[SinePluck, GlidingSine],
        ];
        for a in InstrumentId::ALL {
            for b in InstrumentSet::all_for(a.definition().element).iter() {
                let alike = groups
                    .iter()
                    .any(|all| all.contains(&a) && all.contains(&b));
                assert!(a == b || a.resembles(b) == alike, "{a:?} {b:?}");
            }
        }
    }

    /// Every pair of which the first can turn into the second, with their profiles. Nothing in them
    /// moves by itself, so that only the way from one to the other counts.
    fn morphs() -> impl Iterator<Item = ([InstrumentId; 2], [Profile; 2])> {
        let still = |id: InstrumentId| {
            let profile = id.definition().profile;
            Profile {
                motion: 0.0,
                tide: 0.0,
                waves: Waves {
                    movement: 0.0,
                    ..profile.waves
                },
                ..profile
            }
        };
        let ids = InstrumentId::ALL.into_iter();
        let pairs = ids.flat_map(|a| InstrumentId::ALL.map(|b| [a, b]));
        pairs
            .filter(|[a, b]| (*a as u8) < *b as u8 && a.resembles(*b))
            .map(move |pair| (pair, pair.map(still)))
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

    #[test]
    fn every_morph_is_even_from_end_to_end() {
        const STEPS: usize = 8;
        for ([id, other], [from, to]) in morphs() {
            let is_held = held().any(|held| held == id);
            let is_noise = id.definition().element == Element::TunedNoise;
            let sounds: Vec<_> = (0..=STEPS)
                .map(|step| {
                    let mut player = Player::new(id);
                    player.profile = match step {
                        0 => from,
                        STEPS => to,
                        _ => from.blend(&to, step as f32 / STEPS as f32),
                    };
                    for &pitch in chord(id.definition().element) {
                        player.press(pitch);
                    }
                    if is_held {
                        player.play(player.profile.attack * 2.5);
                    }
                    // Noise takes longer to show its level.
                    player.play(if is_noise { 60.0 } else { 11.0 })
                })
                .collect();
            let loudness: Vec<_> = sounds.iter().map(Recording::loudness).collect();
            let rise = (loudness[STEPS] - loudness[0]) / STEPS as f32;
            let uneven = (0..=STEPS).map(|step| loudness[0] + rise * step as f32 - loudness[step]);
            let uneven = uneven.fold(0.0, |most: f32, off| most.max(off.abs()));
            let colors: Vec<_> = sounds.iter().map(colors).collect();
            let steps = colors.windows(2).map(|pair| distance(&pair[0], &pair[1]));
            let largest = steps.fold(0.0, f64::max);
            let whole = distance(&colors[0], &colors[STEPS]);
            let tremble = sounds.iter().map(Recording::tremble).fold(0.0, f64::max);
            println!(
                "{id:?} to {other:?}: {uneven:.1} dB off, {largest:.2} of {whole:.2} in one step, \
                 tremble {tremble:.3}"
            );
            assert!(uneven < 1.5, "{id:?} to {other:?}: {loudness:?}");
            assert!(
                largest < if is_held { 0.2 } else { 0.4 },
                "{id:?} to {other:?}"
            );
            assert!(tremble < 0.025, "{id:?} to {other:?}");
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
        for ([id, other], [from, to]) in morphs().filter(|([id, _], _)| held().any(|h| h == *id)) {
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
                player.play(0.085);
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
        }
    }

    #[test]
    fn held_instruments_are_equally_loud_and_drift_changes_little_of_that() {
        for id in held().filter(|id| id.definition().profile.sustain > 0.0) {
            let [usual, low, high] = [0.0, -1.0, 1.0].map(|place| {
                let mut player = playing(id);
                let definition = id.definition();
                player.profile = definition.profile.drifted(&definition.drift, |_, _| place);
                player.play(player.profile.attack * 2.5);
                let heard = player.play(60.0);
                let depth = heard.tremble();
                assert!(depth < 0.025, "{id:?} at {place}: {depth}");
                heard.loudness()
            });
            assert_is_usual(id, usual);
            for loudness in [low, high] {
                let louder = loudness - usual;
                assert!(louder.abs() < 1.2, "{id:?}: {louder} dB");
            }
        }
    }

    #[test]
    fn notes_fade_in_and_out_and_leave_silence() {
        for id in held() {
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
        }
    }

    #[test]
    fn tones_never_tremble() {
        // Air is steady enough as a whole, which another test checks.
        let is_air = |id| matches!(id, InstrumentId::Brown | InstrumentId::Airy);
        let steady = held().filter(|&id| id.definition().profile.sustain > 0.0 && !is_air(id));
        for id in steady {
            let mut player = Player::new(id);
            player.press(57);
            player.play(player.profile.attack * 2.5);
            let depth = player.play(20.0).tremble();
            assert!(depth < 0.02, "{id:?}: {depth}");
        }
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
    fn pads_and_drones_are_as_steady_on_one_speaker_as_on_two() {
        for id in held() {
            if !matches!(id.definition().element, Element::Pads | Element::Drone) {
                continue;
            }
            let mut player = playing(id);
            player.play(player.profile.attack * 2.5);
            let heard = player.play(60.5);
            let [both, one] = [&heard, &heard.mono()].map(movement);
            println!("{id:?} moves by {both:.1} dB on two speakers, {one:.1} dB on one");
            assert!(one < both + 1.0, "{id:?}: {both} {one}");
        }
    }

    #[test]
    fn restored_instrument_continues_exactly_and_is_small() {
        let every = InstrumentId::ALL.map(|id| (id, id.definition().profile));
        let halfway = morphs().map(|([id, _], [from, to])| (id, from.blend(&to, 0.5)));
        for (id, mut profile) in every.into_iter().chain(halfway) {
            // Voices then differ in every instrument that can set them apart, and breathe.
            profile.tolerance = 1.0;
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
        }
    }

    #[test]
    fn extreme_settings_stay_bounded() {
        for id in InstrumentId::ALL {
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
        }
    }

    #[test]
    fn nothing_allocates_while_playing() {
        for id in InstrumentId::ALL {
            let mut player = playing(id);
            let mut block = StereoBlock::SILENCE;
            let allocations = allocation_counter::measure(|| {
                player.press(60);
                let instrument = player.instrument.get_mut();
                instrument.render(&player.profile, &player.music, block.slice_mut(0..BLOCK));
                player.release(60);
            });
            assert_eq!(allocations.count_total, 0, "{id:?}");
        }
    }
}
