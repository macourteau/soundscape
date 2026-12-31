//! Instruments that hold the ground note.

use super::{Definition, Drift, Profile, harmonics};
use crate::element::Element;

/// How the drones drift that do not come and go.
const STEADY: Drift = Drift {
    attack: 0.3,
    release: 0.3,
    motion: 0.15,
    motion_time: 0.6,
    tide: 0.3,
    ..Drift::NONE
};

/// Few harmonics, like the stops of a small organ, swelling one after the other.
pub(super) const SLOW_ORGAN: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0714,
        attack: 3.0,
        release: 5.0,
        partials: harmonics(&[
            1.0, 0.6, 0.42, 0.34, 0.08, 0.16, 0.04, 0.12, 0.0, 0.04, 0.0, 0.03,
        ]),
        detune: 0.12,
        cutoff: 700.0,
        motion: 0.55,
        motion_time: 40.0,
        tide: 0.4,
        width: 0.6,
        reverb_send: 0.3,
        ..Profile::PLAIN
    },
    drift: STEADY,
};

/// Many harmonics that move more, like a harmonium with the lid closed.
pub(super) const SOFT_REED: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.082,
        attack: 4.0,
        release: 5.0,
        partials: harmonics(&[
            0.8, 0.7, 0.75, 0.55, 0.6, 0.42, 0.45, 0.32, 0.34, 0.25, 0.26, 0.2, 0.2, 0.16, 0.15,
            0.12,
        ]),
        detune: 0.18,
        cutoff: 480.0,
        motion: 0.55,
        motion_time: 28.0,
        tide: 0.4,
        width: 0.7,
        reverb_send: 0.3,
        ..Profile::PLAIN
    },
    drift: STEADY,
};

/// The slow organ with a wind that comes and goes: its stops swell nearly from silence, and its
/// filter opens much wider.
pub(super) const BREATHING_ORGAN: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.097,
        motion: 0.85,
        motion_time: 34.0,
        tide: 0.9,
        ..SLOW_ORGAN.profile
    },
    drift: Drift {
        // More would make it louder and quieter as a whole.
        motion: 0.06,
        tide: 0.6,
        ..STEADY
    },
};

/// The soft reed, moving in the same way.
pub(super) const BREATHING_REED: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0924,
        motion: 0.85,
        motion_time: 30.0,
        tide: 0.9,
        ..SOFT_REED.profile
    },
    drift: Drift {
        motion: 0.06,
        tide: 0.6,
        ..STEADY
    },
};

/// A stopped organ pipe, which has only the odd harmonics.
pub(super) const HOLLOW_PIPE: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0889,
        attack: 3.0,
        release: 5.0,
        partials: harmonics(&[1.0, 0.0, 0.36, 0.0, 0.14, 0.0, 0.06]),
        detune: 0.12,
        cutoff: 650.0,
        motion: 0.5,
        motion_time: 36.0,
        tide: 0.4,
        width: 0.6,
        reverb_send: 0.35,
        ..Profile::PLAIN
    },
    drift: STEADY,
};

/// A bowl rubbed along its rim: almost a sine, which sways slowly from side to side.
pub(super) const RUBBED_BOWL: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0821,
        attack: 5.0,
        release: 7.0,
        partials: harmonics(&[1.0, 0.45, 0.15, 0.05]),
        detune: 0.4,
        // High notes are nearly pure, and the lowest keep enough harmonics for small speakers.
        cutoff: 300.0,
        motion: 0.35,
        motion_time: 30.0,
        tide: 0.3,
        width: 0.8,
        reverb_send: 0.45,
        ..Profile::PLAIN
    },
    drift: STEADY,
};

/// Someone blowing softly across a bottle, in long breaths that open and close the sound.
///
/// Its breath stays far below the tone, because noise next to a tone makes it quiver. The lowest
/// notes have none around their fundamental, where it would rumble. Theirs is heard around the third
/// and fourth harmonic.
pub(super) const BLOWN_BOTTLE: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0966,
        attack: 4.0,
        release: 5.0,
        partials: harmonics(&[1.0, 0.06, 0.3, 0.2]),
        detune: 0.1,
        air: 0.2,
        cutoff: 450.0,
        motion: 0.7,
        motion_time: 18.0,
        tide: 0.7,
        width: 0.7,
        reverb_send: 0.35,
        ..Profile::PLAIN
    },
    drift: STEADY,
};

/// A long string that hums while its overtones come forward one after the other.
///
/// The first few are stronger than the fundamental, as where the body of an instrument is small for
/// its string. Many high ones would buzz. The fifth harmonic is left out, because it would sound as
/// a major third over a minor chord whenever it comes forward. In a fifth, a ninth one would flutter
/// against the sixth one of the upper note, and so would the sixth one against the fourth if the
/// pairs swayed faster.
pub(super) const HUMMING_STRING: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0672,
        attack: 4.0,
        release: 6.0,
        partials: harmonics(&[0.6, 0.7, 0.8, 0.7, 0.0, 0.55, 0.4, 0.25]),
        detune: 0.2,
        cutoff: 1200.0,
        motion: 0.8,
        motion_time: 18.0,
        tide: 0.4,
        width: 0.85,
        reverb_send: 0.35,
        ..Profile::PLAIN
    },
    drift: Drift {
        motion: 0.06,
        ..STEADY
    },
};
