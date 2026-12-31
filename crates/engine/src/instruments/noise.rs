//! The broadband bed: noise that gets weaker towards the top, like a distant waterfall.

use super::{Definition, Drift, Profile};
use crate::element::Element;

pub(super) const BROWN: Definition = Definition {
    element: Element::Noise,
    profile: Profile {
        level: 0.705,
        attack: 4.0,
        release: 5.0,
        cutoff: 459.0,
        slope: 0.714,
        width: 0.67,
        ..Profile::PLAIN
    },
    drift: Drift {
        slope: 0.2,
        ..Drift::NONE
    },
};

pub(super) const FAR_WIND: Definition = Definition {
    element: Element::Noise,
    profile: Profile {
        level: 0.69,
        attack: 5.0,
        release: 6.0,
        cutoff: 528.0,
        // On average it is as dark as the brown one, and it gets darker and brighter from there.
        slope: 0.797,
        width: 0.67,
        // Near gusts are quicker. From afar they blend into waves of half a minute to a minute.
        motion: 0.51,
        motion_time: 45.0,
        ..Profile::PLAIN
    },
    drift: Drift {
        cutoff: 0.1,
        motion: 0.05,
        motion_time: 0.3,
        ..Drift::NONE
    },
};
