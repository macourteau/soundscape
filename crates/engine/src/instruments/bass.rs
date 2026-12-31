//! Low instruments. Their harmonics keep them audible on headphones that lack deep bass.
//!
//! All are in the middle, where low sound belongs, and nearly dry.

use super::{
    Definition, Drift, PARTIALS, Partial, Profile, Waves, harmonics, profile::sawtooth,
    struck::ringing,
};
use crate::element::Element;

/// How the held basses with a slow attack drift, and those with a quick one.
const SLOW: Drift = Drift {
    attack: 0.8,
    release: 0.5,
    cutoff: 0.2,
    ..Drift::NONE
};
const QUICK: Drift = Drift {
    attack: 0.6,
    ..SLOW
};

/// Where a note fades by itself, its attack also decides how loud it gets.
const PLUCKED: Drift = Drift {
    attack: 0.3,
    ..SLOW
};

/// A soft body for long notes.
pub(super) const ROUND: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.196,
        attack: 0.15,
        decay: 2.0,
        sustain: 0.518,
        release: 1.8,
        partials: harmonics(&[1.0, 0.6, 0.4, 0.22, 0.14, 0.08, 0.05, 0.03]),
        cutoff: 260.0,
        sweep: 0.6,
        sweep_time: 1.5,
        reverb_send: 0.05,
        ..Profile::PLAIN
    },
    drift: SLOW,
};

/// A short, springy note: the filter closes quickly and upper partials die first.
pub(super) const RUBBER: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.181,
        attack: 0.02,
        decay: 1.6,
        sustain: 0.0,
        release: 0.8,
        partials: damped(
            0.5,
            &[
                1.0, 0.62, 0.45, 0.32, 0.25, 0.2, 0.16, 0.13, 0.1, 0.08, 0.06, 0.05, 0.04, 0.03,
                0.02, 0.02,
            ],
        ),
        cutoff: 210.0,
        resonance: 1.6,
        sweep: 1.6,
        sweep_time: 0.35,
        reverb_send: 0.06,
        echo_send: 0.08,
        ..Profile::PLAIN
    },
    drift: PLUCKED,
};

/// Almost only the fundamental, with just enough above it to be heard anywhere. That little comes
/// and goes slowly, so that a long note is not the same from start to end.
pub(super) const SUB: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.159,
        attack: 0.2,
        decay: 3.0,
        sustain: 0.678,
        release: 2.2,
        partials: harmonics(&[1.0, 0.6, 0.36, 0.2]),
        narrowing: 0.3,
        cutoff: 240.0,
        sweep: 0.5,
        sweep_time: 1.5,
        motion_time: 16.0,
        ..Profile::PLAIN
    },
    drift: SLOW,
};

/// A dark sawtooth that closes slowly. It sounds nearly like [`VELVET`], which is made in another
/// way, and so links the two kinds of bass.
pub(super) const SLOW_ANALOGUE: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.193,
        attack: 0.1,
        decay: 2.0,
        sustain: 0.542,
        release: 1.2,
        partials: harmonics(&sawtooth()),
        cutoff: 195.0,
        resonance: 0.95,
        sweep: 1.05,
        sweep_time: 0.95,
        reverb_send: 0.05,
        ..Profile::PLAIN
    },
    drift: SLOW,
};

/// A sawtooth that begins with a bite and closes to a soft hum, behind a filter that does not ring.
pub(super) const VELVET: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.124,
        attack: 0.035,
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
    drift: QUICK,
};

/// A pulse whose width moves, so that no two notes have quite the same color.
pub(super) const REEDY: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.1175,
        attack: 0.035,
        decay: 2.2,
        sustain: 0.85,
        release: 1.3,
        waves: Waves {
            pulse: 1.0,
            pulse_width: 0.32,
            movement: 0.1,
            ..Waves::NONE
        },
        drive: 2.0,
        cutoff: 320.0,
        resonance: 1.4,
        sweep: 0.9,
        sweep_time: 1.0,
        motion_time: 24.0,
        reverb_send: 0.05,
        ..Profile::PLAIN
    },
    drift: QUICK,
};

/// A double bass, plucked: long and woody. As in the real one, whose body is small for its lowest
/// notes, the octave is as strong as the note itself. The higher a harmonic, the sooner it is gone,
/// so that the note begins bright and is dark after a tenth of a second. The fifth one is weak
/// because the string is plucked at a fifth of its length.
pub(super) const UPRIGHT: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.178,
        attack: 0.008,
        decay: 3.2,
        sustain: 0.0,
        release: 0.5,
        pluck: 1.0,
        finger: 0.2,
        partials: ringing(&[
            (1.0, 1.0, 0.0),
            (2.0, 1.1, 0.8),
            (3.0, 0.22, 2.0),
            (4.0, 0.12, 4.0),
            (5.0, 0.08, 10.0),
            (6.0, 0.14, 12.0),
            (7.0, 0.12, 15.0),
            (8.0, 0.12, 18.0),
            (9.0, 0.12, 24.0),
            (10.0, 0.11, 28.0),
            (11.0, 0.1, 32.0),
            (12.0, 0.1, 36.0),
            (13.0, 0.09, 40.0),
            (14.0, 0.08, 44.0),
            (15.0, 0.08, 48.0),
            (16.0, 0.07, 52.0),
        ]),
        cutoff: 500.0,
        reverb_send: 0.08,
        echo_send: 0.05,
        ..Profile::PLAIN
    },
    drift: PLUCKED,
};

/// A double bass plucked with the soft side of the finger, so that no pluck draws attention to
/// itself. The octave is stronger than the note, and it stays while the little that is above it goes
/// at once. There is no fifth harmonic, because the string is plucked at a fifth of its length.
pub(super) const SOFT_UPRIGHT: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.127,
        attack: 0.045,
        decay: 2.1,
        sustain: 0.0,
        release: 0.6,
        partials: damped(0.5, &[1.0, 1.4, 0.35, 0.15, 0.0, 0.2, 0.1, 0.1]),
        cutoff: 220.0,
        resonance: 1.3,
        sweep: 1.2,
        sweep_time: 0.08,
        reverb_send: 0.08,
        echo_send: 0.05,
        ..Profile::PLAIN
    },
    drift: PLUCKED,
};

/// A string muted by the palm: a short thump with a pitch, whose harmonics fade quickly.
pub(super) const PALMED: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.277,
        attack: 0.025,
        decay: 0.8,
        sustain: 0.0,
        release: 0.4,
        partials: damped(2.0, &[1.0, 0.9, 0.5, 0.25, 0.1]),
        cutoff: 260.0,
        sweep: 0.7,
        sweep_time: 0.15,
        reverb_send: 0.06,
        echo_send: 0.12,
        ..Profile::PLAIN
    },
    drift: PLUCKED,
};

/// The low end of an electric piano: a round tone with a body of low harmonics, and a short ring
/// three octaves above it.
pub(super) const LOW_TINES: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.199,
        attack: 0.045,
        decay: 2.0,
        sustain: 0.0,
        release: 0.7,
        partials: damped(0.9, &[1.0, 0.8, 0.3, 0.3, 0.0, 0.0, 0.0, 0.3]),
        cutoff: 600.0,
        reverb_send: 0.1,
        echo_send: 0.1,
        ..Profile::PLAIN
    },
    drift: PLUCKED,
};

/// A single tone driven into a curve, which makes all of its harmonics. It gets darker as it fades,
/// because a quieter tone is bent less. It fades so slowly that most notes end before they reach
/// their sustained level, which is therefore a little quieter than that of other basses.
pub(super) const WARM_SUB: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.208,
        attack: 0.12,
        decay: 4.0,
        sustain: 0.577,
        release: 1.8,
        partials: harmonics(&[
            1.0, 0.226, 0.078, 0.063, 0.004, 0.0135, 0.0043, 0.0025, 0.0016,
        ]),
        // So far above them that they hardly follow the brightness.
        cutoff: 2000.0,
        reverb_send: 0.05,
        ..Profile::PLAIN
    },
    drift: SLOW,
};

/// Like a stopped organ pipe in the bass: the third harmonic, which comes and goes, and little
/// above it. A whole square wave would have a strong fifth and seventh, which sound as a major third
/// and a flat seventh over every chord.
pub(super) const HOLLOW: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.235,
        attack: 0.15,
        decay: 2.0,
        sustain: 0.532,
        release: 1.8,
        partials: harmonics(&[1.0, 0.0, 0.36, 0.0, 0.05, 0.0, 0.03]),
        narrowing: 0.35,
        cutoff: 400.0,
        sweep: 0.4,
        sweep_time: 1.5,
        motion_time: 18.0,
        reverb_send: 0.05,
        ..Profile::PLAIN
    },
    drift: SLOW,
};

/// Harmonics that fade the sooner the higher they are, as on a plucked string: each has `step` more
/// damping than the one below it.
const fn damped(step: f32, levels: &[f32]) -> [Partial; PARTIALS] {
    let mut partials = harmonics(levels);
    let mut index = 0;
    while index < levels.len() {
        partials[index].damping = step * index as f32;
        index += 1;
    }
    partials
}

#[cfg(test)]
mod tests {
    use std::array;

    use crate::instruments::{InstrumentId, testing::Player};

    /// The lowest D of a double bass with an extension, in hertz.
    const D: f64 = 73.4;

    #[test]
    fn no_peak_travels_through_the_harmonics_of_velvet() {
        // The filter closes over them after the strike. If it rings, that is heard as a zip.
        let mut player = Player::new(InstrumentId::Velvet);
        player.press(38);
        let heard = player.play(1.0);
        for at in [0.03, 0.06, 0.1, 0.15, 0.2, 0.3, 0.45] {
            let few_cycles = heard.between(at, at + 4.0 / D as f32);
            let levels: [f32; 8] =
                array::from_fn(|n| 20.0 * few_cycles.amplitude(D * (n + 1) as f64).log10());
            println!("{at} s: {levels:.0?}");
            assert!(levels.is_sorted_by(|a, b| a > b), "{at}: {levels:?}");
        }
    }
}
