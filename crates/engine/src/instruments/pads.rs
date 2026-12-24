//! Instruments for wide, slow chords.

use super::{Definition, Drift, Partial, Profile, harmonics, profile::sawtooth};
use crate::element::Element;

/// How pads drift.
const DRIFT: Drift = Drift {
    attack: 0.3,
    release: 0.3,
    cutoff: 0.35,
    motion: 0.15,
    motion_time: 0.4,
    ..Drift::NONE
};

/// A dark sawtooth that opens as it swells.
pub(super) const WARM_ANALOGUE: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.0574,
        attack: 3.5,
        release: 7.0,
        partials: harmonics(&sawtooth()),
        detune: 0.45,
        cutoff: 650.0,
        sweep: -1.0,
        sweep_time: 7.0,
        motion: 0.5,
        motion_time: 22.0,
        width: 0.9,
        reverb_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Sparse partials like those of metal bars. The faint ones between the harmonics tell it from an
/// organ.
pub(super) const BOWED_METAL: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.0606,
        attack: 5.0,
        release: 9.0,
        partials: [
            Partial::steady(1.0, 1.0),
            Partial::steady(2.0, 0.22),
            Partial::steady(3.0, 0.1),
            Partial::steady(4.0, 0.42),
            Partial::steady(5.4, 0.05),
            Partial::steady(6.0, 0.0),
            Partial::steady(7.0, 0.0),
            Partial::steady(8.0, 0.1),
            Partial::steady(8.93, 0.03),
            Partial::steady(10.0, 0.05),
            Partial::steady(11.0, 0.0),
            Partial::steady(12.0, 0.0),
            Partial::steady(13.0, 0.0),
            Partial::steady(14.0, 0.0),
            Partial::steady(15.0, 0.0),
            Partial::steady(16.0, 0.0),
        ],
        detune: 0.3,
        cutoff: 1500.0,
        motion: 0.55,
        motion_time: 18.0,
        width: 1.0,
        reverb_send: 0.6,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// An old string machine: thin below, silky above and wide.
pub(super) const SOFT_STRINGS: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.043,
        attack: 2.5,
        release: 5.0,
        partials: harmonics(&[
            0.6, 0.7, 0.62, 0.52, 0.44, 0.38, 0.33, 0.29, 0.26, 0.23, 0.2, 0.18, 0.16, 0.15, 0.14,
            0.13,
        ]),
        detune: 0.7,
        cutoff: 1500.0,
        motion: 0.4,
        motion_time: 11.0,
        width: 1.0,
        reverb_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Flutes with much breath around their tone.
pub(super) const BREATH_FLUTES: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.0534,
        attack: 3.0,
        release: 5.0,
        partials: harmonics(&[1.0, 0.2, 0.1, 0.05]),
        detune: 0.25,
        air: 0.5,
        cutoff: 1500.0,
        motion: 0.4,
        motion_time: 16.0,
        width: 0.9,
        reverb_send: 0.55,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Clarinets from afar, which have hardly any even harmonics.
pub(super) const HOLLOW_WOOD: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.0565,
        attack: 3.0,
        release: 6.0,
        partials: harmonics(&[1.0, 0.0, 0.42, 0.0, 0.26, 0.0, 0.17, 0.0, 0.1]),
        detune: 0.3,
        cutoff: 900.0,
        motion: 0.4,
        motion_time: 20.0,
        width: 0.8,
        reverb_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};
