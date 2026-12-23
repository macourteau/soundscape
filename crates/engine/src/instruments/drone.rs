//! Instruments that hold the ground note.

use super::{Definition, Profile, harmonics};
use crate::element::Element;

/// Few harmonics, like the stops of a small organ, swelling one after the other.
pub(super) const SLOW_ORGAN: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0765,
        attack: 3.0,
        release: 5.0,
        partials: harmonics(&[
            1.0, 0.6, 0.42, 0.34, 0.08, 0.16, 0.04, 0.12, 0.0, 0.04, 0.0, 0.03,
        ]),
        detune: 0.12,
        cutoff: 700.0,
        motion: 0.55,
        motion_time: 40.0,
        width: 0.6,
        reverb_send: 0.3,
        ..Profile::PLAIN
    },
    effects: &[],
};

/// Many harmonics that move more, like a harmonium with the lid closed.
pub(super) const SOFT_REED: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0809,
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
        width: 0.7,
        reverb_send: 0.3,
        ..Profile::PLAIN
    },
    effects: &[],
};
