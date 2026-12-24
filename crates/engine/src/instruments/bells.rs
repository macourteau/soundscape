//! Bells: soft strikes that ring for many seconds and overlap.

use super::{Definition, Drift, Profile, struck::ringing};
use crate::element::Element;

/// A struck glass bowl.
pub(super) const SMALL_GLASS: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.19,
        attack: 0.018,
        partials: ringing(&[
            (1.0, 1.0, 0.46),
            (2.32, 0.45, 0.85),
            (4.25, 0.35, 1.6),
            (6.63, 0.18, 2.9),
            (9.38, 0.06, 4.4),
        ]),
        detune: 0.35,
        cutoff: 1400.0,
        width: 0.4,
        reverb_send: 0.6,
        echo_send: 0.45,
        ..Profile::PLAIN
    },
    drift: Drift {
        attack: 0.4,
        cutoff: 0.4,
        echo_send: 0.7,
        ..Drift::NONE
    },
    effects: &[],
};

/// A small cast bell.
pub(super) const BRONZE: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.155,
        attack: 0.03,
        // The fourth one is the third of a church bell, which is always minor. Here it follows the
        // harmony.
        partials: ringing(&[
            (1.0, 1.0, 0.54),
            (2.0, 0.5, 0.93),
            (0.5, 0.5, 0.31),
            (1.2, 0.4, 0.64),
            (1.5, 0.2, 0.92),
            (2.97, 0.25, 1.7),
            (4.34, 0.15, 2.6),
            (5.86, 0.08, 3.6),
        ]),
        detune: 0.3,
        cutoff: 1100.0,
        width: 0.4,
        reverb_send: 0.55,
        echo_send: 0.35,
        ..Profile::PLAIN
    },
    drift: Drift {
        attack: 0.4,
        cutoff: 0.4,
        echo_send: 0.7,
        ..Drift::NONE
    },
    effects: &[],
};
