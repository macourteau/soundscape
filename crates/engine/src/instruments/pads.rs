//! Instruments for wide, slow chords.

use super::{Definition, Drift, PARTIALS, Partial, Profile, harmonics};
use crate::element::Element;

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
        echo_send: 0.1,
        ..Profile::PLAIN
    },
    drift: Drift {
        attack: 0.3,
        release: 0.3,
        cutoff: 0.35,
        motion: 0.15,
        motion_time: 0.4,
        echo_send: 0.5,
        ..Drift::NONE
    },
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
            Partial::steady(8.0, 0.1),
            Partial::steady(8.93, 0.03),
            Partial::steady(10.0, 0.05),
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
        ],
        detune: 0.3,
        cutoff: 1500.0,
        motion: 0.55,
        motion_time: 18.0,
        width: 1.0,
        reverb_send: 0.6,
        echo_send: 0.15,
        ..Profile::PLAIN
    },
    drift: Drift {
        attack: 0.3,
        release: 0.3,
        cutoff: 0.35,
        motion: 0.15,
        motion_time: 0.4,
        echo_send: 0.5,
        ..Drift::NONE
    },
    effects: &[],
};

/// Levels of the harmonics of a sawtooth.
const fn sawtooth() -> [f32; PARTIALS] {
    let mut levels = [0.0; PARTIALS];
    let mut index = 0;
    while index < PARTIALS {
        levels[index] = 1.0 / (index + 1) as f32;
        index += 1;
    }
    levels
}
