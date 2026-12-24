//! Bells: soft strikes that ring for many seconds and overlap.

use super::{Definition, Drift, Profile, struck::ringing};
use crate::element::Element;

/// How all bells drift.
const DRIFT: Drift = Drift {
    attack: 0.4,
    cutoff: 0.4,
    echo_send: 0.7,
    ..Drift::NONE
};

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
    drift: DRIFT,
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
    drift: DRIFT,
    effects: &[],
};

/// A metal bowl struck with a soft mallet, long and swaying slowly.
pub(super) const SINGING_BOWL: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.1941,
        attack: 0.05,
        partials: ringing(&[
            (1.0, 1.0, 0.4),
            (2.77, 0.55, 0.6),
            (5.18, 0.3, 1.2),
            (8.16, 0.1, 2.4),
        ]),
        detune: 0.6,
        cutoff: 1000.0,
        width: 0.35,
        reverb_send: 0.5,
        echo_send: 0.3,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A vibraphone with soft mallets and its motor off.
pub(super) const SOFT_VIBES: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.1993,
        attack: 0.02,
        partials: ringing(&[(1.0, 1.0, 0.7), (4.0, 0.3, 1.6), (10.0, 0.05, 5.0)]),
        detune: 0.25,
        cutoff: 1600.0,
        width: 0.45,
        reverb_send: 0.5,
        echo_send: 0.45,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A wet finger on the rim of a glass. It swells instead of striking.
pub(super) const RUBBED_GLASS: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.2312,
        attack: 0.35,
        partials: ringing(&[(1.0, 1.0, 0.55), (2.0, 0.3, 0.7), (3.0, 0.1, 0.9)]),
        detune: 0.45,
        cutoff: 1600.0,
        width: 0.5,
        reverb_send: 0.65,
        echo_send: 0.35,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A short, warm bar of wood, tuned like that of a xylophone.
pub(super) const ROSEWOOD: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.246,
        attack: 0.012,
        partials: ringing(&[(1.0, 1.0, 1.9), (3.0, 0.45, 5.0), (6.2, 0.2, 11.0)]),
        detune: 0.3,
        cutoff: 1300.0,
        width: 0.45,
        reverb_send: 0.6,
        echo_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};
