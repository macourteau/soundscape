//! Pitches, chords and the harmonic plan that every melodic element shares.

use serde::{Deserialize, Serialize};

use crate::time::SampleTime;

/// A note number: 69 is the A of 440 Hz, and each step is a semitone.
///
/// It names a note. Its exact frequency depends on the [`Tuning`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(transparent)]
pub struct Pitch(pub u8);

impl Pitch {
    /// The pitch this many semitones higher.
    #[must_use]
    pub const fn up(self, semitones: u8) -> Self {
        Self(self.0 + semitones)
    }

    /// The pitch without its octave.
    #[must_use]
    pub const fn class(self) -> PitchClass {
        PitchClass(self.0 % 12)
    }
}

/// A note name without its octave: 0 is C, 11 is B.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(try_from = "u8")]
pub struct PitchClass(u8);

impl PitchClass {
    /// C, where counting starts.
    pub const C: Self = Self(0);
    /// D, the key of the default scene.
    pub const D: Self = Self(2);

    /// The pitch class this many semitones higher.
    #[must_use]
    pub const fn up(self, semitones: u8) -> Self {
        Self((self.0 + semitones % 12) % 12)
    }

    /// Semitones from `lower` up to this pitch class, 0 to 11.
    #[must_use]
    pub const fn above(self, lower: Self) -> u8 {
        (self.0 + 12 - lower.0) % 12
    }

    /// The lowest pitch of this class that is not below `floor`.
    #[must_use]
    pub const fn at_or_above(self, floor: Pitch) -> Pitch {
        Pitch(floor.0 + self.above(floor.class()))
    }
}

impl TryFrom<u8> for PitchClass {
    type Error = NotAPitchClass;

    fn try_from(semitones: u8) -> Result<Self, NotAPitchClass> {
        if semitones < 12 {
            Ok(Self(semitones))
        } else {
            Err(NotAPitchClass)
        }
    }
}

/// A number does not name a pitch class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a pitch class must be from 0 (C) to 11 (B)")]
pub struct NotAPitchClass;

/// The notes of the scale, from the brightest mode to the darkest. Neighbours differ by one note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Major with a raised fourth.
    Lydian,
    /// Major.
    Major,
    /// Major with a lowered seventh.
    Mixolydian,
    /// Minor with a raised sixth.
    Dorian,
    /// Natural minor.
    Minor,
    /// Minor with a lowered second.
    Phrygian,
}

impl Mode {
    /// Every mode, from the brightest to the darkest.
    pub const ALL: [Self; 6] = [
        Self::Lydian,
        Self::Major,
        Self::Mixolydian,
        Self::Dorian,
        Self::Minor,
        Self::Phrygian,
    ];

    /// The seven notes of this mode on a key note.
    #[must_use]
    pub fn scale(self, key: PitchClass) -> PitchClassSet {
        // The notes of a mode are neighbours in the circle of fifths. The brightest mode starts
        // on the key note, and each darker one reaches one fifth further below it.
        let lowest = 12 - self as u8;
        (lowest..lowest + 7)
            .map(|fifths| key.up(fifths * 7 % 12))
            .collect()
    }
}

/// A chord: its root and every pitch class in it, root included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct Chord {
    /// The note the chord is built on.
    pub root: PitchClass,
    /// The notes of the chord.
    pub tones: PitchClassSet,
}

impl Chord {
    /// Builds a chord from semitones above its root. The root itself is always included.
    #[must_use]
    pub fn new(root: PitchClass, intervals: &[u8]) -> Self {
        let tones = intervals.iter().map(|&interval| root.up(interval));
        Self {
            root,
            tones: tones.chain([root]).collect(),
        }
    }
}

/// A set of pitch classes. In messages it is a list.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(from = "Vec<PitchClass>", into = "Vec<PitchClass>")]
pub struct PitchClassSet(#[cfg_attr(feature = "typescript", tsify(type = "PitchClass[]"))] u16);

impl PitchClassSet {
    /// Whether the set holds this pitch class.
    #[must_use]
    pub const fn contains(self, class: PitchClass) -> bool {
        self.0 & (1 << class.0) != 0
    }

    /// The pitch classes that are in both sets.
    #[must_use]
    pub const fn common(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// The pitch classes of this set that are not in `other`.
    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// The number of pitch classes in the set.
    #[must_use]
    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    /// Whether the set holds nothing.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The pitch classes in the set, from C up.
    pub fn iter(self) -> impl Iterator<Item = PitchClass> {
        (0..12)
            .map(PitchClass)
            .filter(move |&class| self.contains(class))
    }
}

impl FromIterator<PitchClass> for PitchClassSet {
    fn from_iter<I: IntoIterator<Item = PitchClass>>(classes: I) -> Self {
        Self(
            classes
                .into_iter()
                .fold(0, |bits, class| bits | 1 << class.0),
        )
    }
}

impl From<Vec<PitchClass>> for PitchClassSet {
    fn from(classes: Vec<PitchClass>) -> Self {
        classes.into_iter().collect()
    }
}

impl From<PitchClassSet> for Vec<PitchClass> {
    fn from(set: PitchClassSet) -> Self {
        set.iter().collect()
    }
}

/// The current chord, the next chord and the times at which they change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub struct HarmonicPlan {
    /// The home note.
    pub key: PitchClass,
    /// The scale on that note.
    pub mode: Mode,
    /// The chord that sounds now.
    pub chord: Chord,
    /// When `next` replaces `chord`.
    pub chord_ends: SampleTime,
    /// The chord after this one.
    pub next: Chord,
    /// When `next` ends in turn.
    pub next_ends: SampleTime,
}

/// The exact size of each step above the key note. Changing the tuning means changing this table.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tuning {
    /// Cents above the key note, for 0 to 11 semitones above it.
    cents: [f64; 12],
}

impl Tuning {
    /// Twelve equal semitones.
    pub const EQUAL: Self = Self {
        cents: [
            0.0, 100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0,
        ],
    };

    /// Frequency in hertz of a pitch in this key. The key note itself is always equally tempered.
    #[must_use]
    pub fn frequency(&self, pitch: Pitch, key: PitchClass) -> f64 {
        let step = pitch.class().above(key);
        let key_note = f64::from(pitch.0) - f64::from(step);
        let semitones = key_note - 69.0 + self.cents[usize::from(step)] / 100.0;
        440.0 * (semitones / 12.0).exp2()
    }

    /// Frequency of the pitch in this key that is nearest to a frequency. No step may be half a
    /// semitone or more away from equal temperament.
    pub(crate) fn nearest(&self, hertz: f64, key: PitchClass) -> f64 {
        let semitones = 69.0 + 12.0 * (hertz / 440.0).log2();
        self.frequency(Pitch(semitones.round() as u8), key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_tuning_ignores_the_key() {
        for key in 0..12 {
            let hertz = Tuning::EQUAL.frequency(Pitch(69), PitchClass(key));
            assert!((hertz - 440.0).abs() < 1e-9, "key {key}: {hertz}");
        }
        let middle_c = Tuning::EQUAL.frequency(Pitch(60), PitchClass::D);
        assert!((middle_c - 261.625_565).abs() < 1e-6);
    }

    #[test]
    fn tuning_table_is_relative_to_the_key() {
        let mut pure = Tuning::EQUAL;
        pure.cents[7] = 701.955;
        let key = Pitch(50);
        let ratio = pure.frequency(Pitch(57), key.class()) / pure.frequency(key, key.class());
        assert!((ratio - 1.5).abs() < 1e-6, "{ratio}");
    }

    #[test]
    fn pitch_classes_wrap_around_the_octave() {
        let b = PitchClass(11);
        assert_eq!(b.up(2), PitchClass(1));
        assert_eq!(PitchClass(1).above(b), 2);
        assert_eq!(PitchClass(1).at_or_above(Pitch(35)), Pitch(37));
        assert_eq!(b.at_or_above(Pitch(35)), Pitch(35));
        assert!(PitchClass::try_from(12).is_err());
    }

    #[test]
    fn modes_have_their_notes_and_neighbours_differ_by_one() {
        let c = PitchClass(0);
        let steps = |mode: Mode| {
            Vec::from(mode.scale(c))
                .iter()
                .map(|n| n.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(steps(Mode::Lydian), [0, 2, 4, 6, 7, 9, 11]);
        assert_eq!(steps(Mode::Major), [0, 2, 4, 5, 7, 9, 11]);
        assert_eq!(steps(Mode::Mixolydian), [0, 2, 4, 5, 7, 9, 10]);
        assert_eq!(steps(Mode::Dorian), [0, 2, 3, 5, 7, 9, 10]);
        assert_eq!(steps(Mode::Minor), [0, 2, 3, 5, 7, 8, 10]);
        assert_eq!(steps(Mode::Phrygian), [0, 1, 3, 5, 7, 8, 10]);
        for pair in Mode::ALL.windows(2) {
            let (brighter, darker) = (pair[0].scale(c), pair[1].scale(c));
            assert_eq!(brighter.without(darker).len(), 1);
        }
    }

    #[test]
    fn chord_holds_its_root_and_intervals() {
        let chord = Chord::new(PitchClass(9), &[3, 7]);
        let tones: Vec<_> = chord.tones.iter().map(|class| class.0).collect();
        assert_eq!(tones, [0, 4, 9]);
        assert_eq!(PitchClassSet::from(Vec::from(chord.tones)), chord.tones);
    }
}
