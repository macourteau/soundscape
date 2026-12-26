//! Bells: soft strikes that ring for many seconds and overlap.

use super::{Definition, Drift, Profile, Unison, struck::ringing};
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

/// A large metal bowl struck with a soft mallet: dark, long and swaying slowly, with a hum an octave
/// below its note.
pub(super) const SINGING_BOWL: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.185,
        attack: 0.08,
        partials: ringing(&[
            (1.0, 1.0, 0.43),
            (2.77, 0.28, 0.7),
            (0.5, 0.14, 0.33),
            (5.18, 0.13, 1.7),
        ]),
        detune: 0.6,
        unison: Unison::opening_in(4.5),
        cutoff: 1800.0,
        width: 0.35,
        reverb_send: 0.5,
        echo_send: 0.3,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A vibraphone with soft mallets, whose motor hardly turns. Its upper partial, two octaves above the
/// note, fades only a little sooner. Without it a bare sine would ring on. The low filter keeps that
/// partial out of high notes, where it would be piercing.
pub(super) const SOFT_VIBES: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.2185,
        attack: 0.02,
        partials: ringing(&[(1.0, 1.0, 0.88), (4.0, 0.5, 1.3)]),
        detune: 0.45,
        cutoff: 900.0,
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
        level: 0.2393,
        attack: 0.35,
        partials: ringing(&[(1.0, 1.0, 0.55), (2.0, 0.26, 0.8), (3.0, 0.16, 1.1)]),
        detune: 0.45,
        cutoff: 2000.0,
        width: 0.5,
        reverb_send: 0.65,
        echo_send: 0.35,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A short, warm bar of wood, tuned like that of a xylophone. Unlike in metal, its upper partials are
/// gone almost at once.
pub(super) const ROSEWOOD: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.246,
        attack: 0.012,
        partials: ringing(&[(1.0, 1.0, 1.8), (3.0, 0.42, 6.0), (6.2, 0.2, 13.0)]),
        detune: 0.3,
        cutoff: 2000.0,
        width: 0.45,
        reverb_send: 0.6,
        echo_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};
