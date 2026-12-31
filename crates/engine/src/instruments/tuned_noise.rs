//! Noise that sounds only around the notes of the chord.
//!
//! Every note of the chord has a few bands. The first partials of the profile are bands of air, and
//! those after them ring. When the chord changes, leaving notes fade while entering ones appear, so
//! that no pitch ever slides.

use super::{Definition, Drift, PARTIALS, Partial, Profile};
use crate::element::Element;

/// How many bands a note has of each kind.
const BANDS: usize = 4;

/// How tuned noise drifts.
const DRIFT: Drift = Drift {
    cutoff: 0.4,
    motion: 0.15,
    motion_time: 0.4,
    ..Drift::NONE
};

/// Air that carries a hint of the chord. Its upper octaves are weak, because they are heard as hiss
/// and not as notes.
pub(super) const AIRY: Definition = Definition {
    element: Element::TunedNoise,
    profile: Profile {
        level: 0.123,
        attack: 5.0,
        release: 6.0,
        partials: bands([(1.0, 1.0), (2.0, 0.8), (4.0, 0.45), (8.0, 0.18)], NO_BANDS),
        cutoff: 2400.0,
        air: 0.028,
        motion: 0.5,
        motion_time: 24.0,
        width: 0.9,
        reverb_send: 0.25,
        ..Profile::PLAIN
    },
    drift: DRIFT,
};

/// Bands that ring like the rims of glasses.
pub(super) const GLASSY: Definition = Definition {
    element: Element::TunedNoise,
    profile: Profile {
        level: 0.118,
        attack: 6.0,
        release: 7.0,
        partials: bands(NO_BANDS, [(1.0, 0.5), (2.0, 1.0), (4.0, 0.6), (8.0, 0.2)]),
        cutoff: 2400.0,
        motion: 0.4,
        motion_time: 30.0,
        width: 0.9,
        reverb_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
};

/// Air from another room: dark, with half of it an octave lower. Its octaves shift against each other
/// like wind that turns, and it stays a little below the others.
pub(super) const NIGHT_AIR: Definition = Definition {
    element: Element::TunedNoise,
    profile: Profile {
        level: 0.158,
        attack: 6.0,
        release: 7.0,
        partials: bands([(1.0, 1.0), (2.0, 0.5), (4.0, 0.2), (0.5, 0.8)], NO_BANDS),
        cutoff: 700.0,
        air: 0.2,
        motion: 0.5,
        motion_time: 28.0,
        gusts: 0.5,
        width: 0.8,
        reverb_send: 0.25,
        ..Profile::PLAIN
    },
    drift: DRIFT,
};

/// A wind harp: tones that take turns, with a fifth in every note.
pub(super) const AEOLIAN: Definition = Definition {
    element: Element::TunedNoise,
    profile: Profile {
        level: 0.125,
        attack: 6.0,
        release: 7.0,
        partials: bands(NO_BANDS, [(1.0, 0.7), (2.0, 1.0), (4.0, 0.4), (3.0, 0.6)]),
        cutoff: 1600.0,
        motion: 0.75,
        motion_time: 36.0,
        width: 1.0,
        reverb_send: 0.5,
        ..Profile::PLAIN
    },
    drift: Drift {
        cutoff: 0.2,
        motion_time: 0.4,
        ..Drift::NONE
    },
};

/// A thin shimmer an octave above the other tones. It has no glare, because what lies above 2 kHz is
/// faint.
pub(super) const FROST: Definition = Definition {
    element: Element::TunedNoise,
    profile: Profile {
        level: 0.094,
        attack: 6.0,
        release: 7.0,
        partials: bands(
            NO_BANDS,
            [(1.0, 0.05), (2.0, 1.0), (4.0, 0.85), (8.0, 0.06)],
        ),
        cutoff: 2400.0,
        motion: 0.4,
        motion_time: 24.0,
        width: 1.0,
        reverb_send: 0.55,
        ..Profile::PLAIN
    },
    drift: DRIFT,
};

/// The ratios and levels of the bands of one kind.
type Bands = [(f32, f32); BANDS];

const NO_BANDS: Bands = [(0.0, 0.0); BANDS];

/// The partials of a profile. Octaves of the note keep their places in all profiles, so that they
/// last while one instrument becomes another.
const fn bands(air: Bands, ringing: Bands) -> [Partial; PARTIALS] {
    let mut partials = [Partial::NONE; PARTIALS];
    let mut index = 0;
    while index < BANDS {
        partials[index] = Partial::steady(air[index].0, air[index].1);
        partials[index + BANDS] = Partial::steady(ringing[index].0, ringing[index].1);
        index += 1;
    }
    partials
}
