//! Low instruments. Their harmonics keep them audible on headphones that lack deep bass.
//!
//! All are in the middle, where low sound belongs, and nearly dry.

use super::{Definition, Drift, Partial, Profile, Waves, harmonics, profile::sawtooth};
use crate::element::Element;

/// A soft body for long notes.
pub(super) const ROUND: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.131,
        attack: 0.15,
        decay: 2.0,
        sustain: 0.7,
        release: 1.8,
        partials: harmonics(&[1.0, 0.6, 0.4, 0.22, 0.14, 0.08, 0.05, 0.03]),
        cutoff: 260.0,
        sweep: 0.6,
        sweep_time: 1.5,
        reverb_send: 0.05,
        ..Profile::PLAIN
    },
    drift: Drift {
        attack: 0.8,
        release: 0.5,
        cutoff: 0.2,
        ..Drift::NONE
    },
    effects: &[],
};

/// A short, springy note: the filter closes quickly and upper partials die first.
pub(super) const RUBBER: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.0895,
        attack: 0.02,
        decay: 1.6,
        sustain: 0.0,
        release: 0.8,
        partials: damped([
            1.0, 0.62, 0.45, 0.32, 0.25, 0.2, 0.16, 0.13, 0.1, 0.08, 0.06, 0.05, 0.04, 0.03, 0.02,
            0.02,
        ]),
        cutoff: 210.0,
        resonance: 1.6,
        sweep: 1.6,
        sweep_time: 0.35,
        reverb_send: 0.06,
        echo_send: 0.08,
        ..Profile::PLAIN
    },
    drift: Drift {
        attack: 0.6,
        release: 0.5,
        cutoff: 0.2,
        ..Drift::NONE
    },
    effects: &[],
};

/// Almost only the fundamental, with just enough above it to be heard anywhere.
pub(super) const SUB: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.107,
        attack: 0.25,
        release: 2.2,
        partials: harmonics(&[1.0, 0.5, 0.28, 0.1]),
        cutoff: 240.0,
        ..Profile::PLAIN
    },
    drift: Drift {
        attack: 0.8,
        release: 0.5,
        cutoff: 0.2,
        ..Drift::NONE
    },
    effects: &[],
};

/// A dark sawtooth that closes slowly. It sounds nearly like [`VELVET`], which is made in another
/// way, and so links the two kinds of bass.
pub(super) const SLOW_ANALOGUE: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.121,
        attack: 0.1,
        decay: 2.0,
        sustain: 0.79,
        release: 1.2,
        partials: harmonics(&sawtooth()),
        cutoff: 195.0,
        resonance: 0.95,
        sweep: 1.05,
        sweep_time: 0.95,
        reverb_send: 0.05,
        ..Profile::PLAIN
    },
    drift: Drift {
        attack: 0.8,
        release: 0.5,
        cutoff: 0.2,
        ..Drift::NONE
    },
    effects: &[],
};

/// A sawtooth that begins with a bite and closes to a soft hum.
pub(super) const VELVET: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.124,
        attack: 0.06,
        decay: 1.8,
        sustain: 0.8,
        release: 1.1,
        waves: Waves {
            sawtooth: 1.0,
            ..Waves::NONE
        },
        cutoff: 185.0,
        resonance: 0.9,
        sweep: 1.1,
        sweep_time: 0.7,
        reverb_send: 0.05,
        ..Profile::PLAIN
    },
    drift: Drift {
        attack: 0.6,
        release: 0.5,
        cutoff: 0.2,
        ..Drift::NONE
    },
    effects: &[],
};

/// A pulse whose width moves, so that no two notes have quite the same color.
pub(super) const REEDY: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.118,
        attack: 0.08,
        decay: 2.2,
        sustain: 0.85,
        release: 1.3,
        waves: Waves {
            pulse: 1.0,
            pulse_width: 0.32,
            movement: 0.1,
            ..Waves::NONE
        },
        cutoff: 190.0,
        sweep: 0.7,
        sweep_time: 1.0,
        motion_time: 24.0,
        reverb_send: 0.05,
        ..Profile::PLAIN
    },
    drift: Drift {
        attack: 0.6,
        release: 0.5,
        cutoff: 0.2,
        ..Drift::NONE
    },
    effects: &[],
};

/// Harmonics that fade the sooner the higher they are, as on a plucked string.
const fn damped(levels: [f32; super::PARTIALS]) -> [Partial; super::PARTIALS] {
    let mut partials = harmonics(&levels);
    let mut index = 0;
    while index < levels.len() {
        partials[index].damping = 0.5 * index as f32;
        index += 1;
    }
    partials
}

#[cfg(test)]
mod tests {
    use crate::{
        element::Element,
        instruments::{InstrumentSet, testing::Player},
    };

    #[test]
    fn basses_are_in_the_middle_and_reach_above_the_lowest_range() {
        for id in InstrumentSet::all_for(Element::Bass).iter() {
            let mut player = Player::new(id);
            player.press(38);
            player.play(0.2);
            let heard = player.play(1.0);
            assert!(heard.left == heard.right, "{id:?}");
            let levels = [73.4, 146.8, 220.2].map(|hertz| heard.amplitude(hertz));
            let upper = levels[1].hypot(levels[2]) / levels[0];
            // Small speakers play the harmonics, from which the ear completes the note.
            assert!((0.2..0.9).contains(&upper), "{id:?}: {upper}");
        }
    }
}
