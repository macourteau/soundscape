//! Leads: quiet and dark, for short phrases.

use super::{
    Case, Definition, Drift, PARTIALS, Partial, Profile, Waves, harmonics, struck::ringing,
};
use crate::element::Element;

/// How the leads with a clear strike drift, and those that swell or glide.
pub(super) const STRUCK: Drift = Drift {
    attack: 0.4,
    cutoff: 0.4,
    echo_send: 0.7,
    ..Drift::NONE
};
const FLOWING: Drift = Drift {
    attack: 0.3,
    cutoff: 0.3,
    ..STRUCK
};

/// A string plucked with a soft finger.
pub(super) const SOFT_PLUCK: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.2,
        attack: 0.016,
        partials: ringing(&[
            (1.0, 1.0, 2.0),
            (2.0, 0.42, 3.7),
            (3.0, 0.33, 5.9),
            (4.0, 0.2, 8.2),
            (5.0, 0.12, 11.0),
            (6.0, 0.08, 14.0),
        ]),
        detune: 0.45,
        cutoff: 1200.0,
        width: 0.2,
        reverb_send: 0.45,
        echo_send: 0.5,
        ..Profile::PLAIN
    },
    drift: STRUCK,
    effects: &[],
};

/// A string that is plucked slowly and rings for longer. With [`SINE_PLUCK`] it lies between the
/// plucked and the gliding leads.
pub(super) const LONG_PLUCK: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.175,
        attack: 0.13,
        partials: ringing(&[(1.0, 1.0, 1.0), (2.0, 0.3, 1.15), (3.0, 0.2, 1.3)]),
        detune: 0.3,
        cutoff: 900.0,
        width: 0.2,
        reverb_send: 0.45,
        echo_send: 0.45,
        ..Profile::PLAIN
    },
    drift: FLOWING,
    effects: &[],
};

/// The same, but each note ends the one before, as on a single string.
pub(super) const SINE_PLUCK: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.11,
        attack: 0.13,
        decay: 3.5,
        sustain: 0.0,
        release: 2.5,
        partials: harmonics(&[1.0, 0.22, 0.12]),
        // Too quick to be heard as a glide.
        glide: 0.02,
        detune: 0.19,
        cutoff: 900.0,
        width: 0.15,
        reverb_send: 0.45,
        echo_send: 0.45,
        ..Profile::PLAIN
    },
    drift: FLOWING,
    effects: &[],
};

/// Almost a sine, which connects the notes of a phrase.
pub(super) const GLIDING_SINE: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.115,
        attack: 0.35,
        decay: 4.0,
        sustain: 0.6,
        release: 1.8,
        partials: harmonics(&[1.0, 0.25, 0.15]),
        cutoff: 700.0,
        detune: 0.19,
        width: 0.15,
        reverb_send: 0.5,
        echo_send: 0.35,
        ..Profile::PLAIN
    },
    drift: FLOWING,
    effects: &[],
};

/// Like a bow drawn softly across low strings, which connects the notes of a phrase.
pub(super) const GLIDING_STRING: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.102,
        attack: 0.3,
        decay: 4.0,
        sustain: 0.65,
        release: 1.6,
        waves: Waves {
            sawtooth: 0.5,
            triangle: 0.5,
            ..Waves::NONE
        },
        detune: 0.15,
        drive: 2.0,
        cutoff: 760.0,
        resonance: 1.2,
        width: 0.15,
        reverb_send: 0.5,
        echo_send: 0.35,
        ..Profile::PLAIN
    },
    drift: FLOWING,
    effects: &[],
};

/// A quiet piano with felt between the hammers and the strings.
pub(super) const FELT_PIANO: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.155,
        attack: 0.02,
        // The strings of a piano fade quickly at first and slowly after that, so the note itself is
        // there twice.
        partials: ringing(&[
            (1.0, 0.7, 0.7),
            (2.0, 0.5, 1.4),
            (3.0, 0.35, 1.9),
            (4.0, 0.2, 2.6),
            (5.0, 0.1, 3.4),
            (6.0, 0.05, 4.4),
            (1.0, 0.35, 2.4),
        ]),
        detune: 0.3,
        cutoff: 620.0,
        width: 0.3,
        reverb_send: 0.5,
        echo_send: 0.35,
        ..Profile::PLAIN
    },
    drift: STRUCK,
    effects: &[],
};

/// An electric piano, with a little bell in its attack.
pub(super) const SOFT_TINES: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.143,
        attack: 0.016,
        partials: ringing(&[
            (1.0, 1.0, 0.95),
            (2.0, 0.1, 1.5),
            (7.0, 0.5, 6.0),
            (8.0, 0.25, 7.0),
        ]),
        detune: 0.4,
        cutoff: 2000.0,
        width: 0.35,
        reverb_send: 0.45,
        echo_send: 0.5,
        ..Profile::PLAIN
    },
    drift: STRUCK,
    effects: &[],
};

/// A plucked metal tongue, with one high overtone that dies at once.
pub(super) const THUMB_PIANO: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.2018,
        attack: 0.011,
        partials: ringing(&[(1.0, 1.0, 2.0), (6.2, 0.5, 9.0)]),
        detune: 0.3,
        cutoff: 1500.0,
        width: 0.35,
        reverb_send: 0.45,
        echo_send: 0.5,
        ..Profile::PLAIN
    },
    drift: STRUCK,
    effects: &[],
};

/// A string plucked in its middle, which leaves only the odd harmonics.
pub(super) const HOLLOW_HARP: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.154,
        attack: 0.012,
        partials: ringing(&[
            (1.0, 1.0, 0.95),
            (3.0, 0.5, 1.9),
            (5.0, 0.3, 3.4),
            (7.0, 0.15, 5.5),
        ]),
        detune: 0.35,
        cutoff: 1300.0,
        width: 0.25,
        reverb_send: 0.5,
        echo_send: 0.45,
        ..Profile::PLAIN
    },
    drift: STRUCK,
    effects: &[],
};

/// A clarinet that glides from note to note.
pub(super) const HOLLOW_GLIDE: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.091,
        attack: 0.3,
        decay: 4.0,
        sustain: 0.65,
        release: 1.6,
        // Nearly a square. The third harmonic makes it hollow, and a triangle would cancel most of
        // that. As the width moves, the second one comes and goes.
        waves: Waves {
            pulse: 1.0,
            pulse_width: 0.45,
            movement: 0.03,
            ..Waves::NONE
        },
        detune: 0.15,
        drive: 1.6,
        cutoff: 1600.0,
        resonance: 1.0,
        motion_time: 14.0,
        width: 0.08,
        reverb_send: 0.55,
        echo_send: 0.4,
        ..Profile::PLAIN
    },
    drift: FLOWING,
    effects: &[],
};

/// A partial that stands for a whole piano note. Its damping says when the note has faded as far as
/// other notes are concerned.
const FADING: [Partial; PARTIALS] = ringing(&[(1.0, 1.0, 0.9)]);

/// An upright piano with a strip of felt in front of its strings, heard from close by. Next to it
/// [`FELT_PIANO`] is a tone that only fades like a piano.
pub(super) const FELT_UPRIGHT: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.265,
        attack: 0.016,
        partials: FADING,
        case: Case {
            size: 0.0,
            felt: 0.6,
            knock: 0.085,
        },
        detune: 0.14,
        cutoff: 1800.0,
        width: 0.45,
        reverb_send: 0.4,
        echo_send: 0.3,
        ..Profile::PLAIN
    },
    drift: STRUCK,
    effects: &[],
};

/// A grand piano, played softly.
pub(super) const GRAND_PIANO: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.24,
        attack: 0.009,
        partials: FADING,
        case: Case {
            size: 1.0,
            felt: 0.0,
            knock: 0.06,
        },
        detune: 0.115,
        cutoff: 3000.0,
        width: 0.9,
        reverb_send: 0.45,
        echo_send: 0.12,
        ..Profile::PLAIN
    },
    drift: STRUCK,
    effects: &[],
};
