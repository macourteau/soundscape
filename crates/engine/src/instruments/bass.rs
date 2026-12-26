//! Low instruments. Their harmonics keep them audible on headphones that lack deep bass.
//!
//! All are in the middle, where low sound belongs, and nearly dry.

use super::{Definition, Drift, PARTIALS, Partial, Profile, Waves, harmonics, profile::sawtooth};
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
    drift: SLOW,
    effects: &[],
};

/// A short, springy note: the filter closes quickly and upper partials die first.
pub(super) const RUBBER: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.0798,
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
    effects: &[],
};

/// Almost only the fundamental, with just enough above it to be heard anywhere. That little comes
/// and goes slowly, so that a long note is not the same from start to end.
pub(super) const SUB: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.108,
        attack: 0.2,
        decay: 3.0,
        sustain: 0.85,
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
    drift: SLOW,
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
    drift: QUICK,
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
    drift: QUICK,
    effects: &[],
};

/// A double bass, plucked: long and woody. As in the real one, whose body is small for its lowest
/// notes, the octave is stronger than the note itself, and it stays while the pluck above it is gone
/// at once. The fifth harmonic is missing because the string is plucked at a fifth of its length.
pub(super) const UPRIGHT: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.0695,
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
    effects: &[],
};

/// A string muted by the palm: a short thump with a pitch, whose harmonics fade quickly.
pub(super) const PALMED: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.158,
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
    effects: &[],
};

/// The low end of an electric piano: a round tone with a body of low harmonics, and a short ring
/// three octaves above it.
pub(super) const LOW_TINES: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.105,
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
    effects: &[],
};

/// A single tone driven into a curve, which makes all of its harmonics. It gets darker as it fades,
/// because a quieter tone is bent less. It fades so slowly that most notes end before they reach
/// their sustained level, which is therefore a little quieter than that of other basses.
pub(super) const WARM_SUB: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.163,
        attack: 0.12,
        decay: 4.0,
        sustain: 0.65,
        release: 1.8,
        // One tone needs no filter. This keeps the harmonics of another bass from getting brighter
        // on the way here.
        cutoff: 240.0,
        drive: 2.0,
        offset: 0.6,
        reverb_send: 0.05,
        ..Profile::PLAIN
    },
    drift: SLOW,
    effects: &[],
};

/// Like a stopped organ pipe in the bass: the third harmonic, which comes and goes, and little
/// above it. A whole square wave would have a strong fifth and seventh, which sound as a major third
/// and a flat seventh over every chord.
pub(super) const HOLLOW: Definition = Definition {
    element: Element::Bass,
    profile: Profile {
        level: 0.146,
        attack: 0.15,
        decay: 2.0,
        sustain: 0.75,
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
    effects: &[],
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
    use crate::{
        audio::SAMPLE_RATE,
        element::Element,
        instruments::{InstrumentId, InstrumentSet, testing::Player},
        test_sound::each,
    };

    /// The lowest D of a double bass with an extension, in hertz.
    const D: f64 = 73.4;

    #[test]
    fn basses_are_in_the_middle_and_reach_above_the_lowest_range() {
        each(InstrumentSet::all_for(Element::Bass).iter(), |id| {
            let mut player = Player::new(id);
            player.press(38);
            player.play(0.2);
            let heard = player.play(1.0);
            assert!(heard.left == heard.right, "{id:?}");
            let harmonics = (2..=8).map(|n| heard.amplitude(D * f64::from(n)));
            let upper = harmonics.fold(0.0, f32::hypot) / heard.amplitude(D);
            println!("{id:?}: {upper:.2}");
            // Small speakers play the harmonics, from which the ear completes the note.
            assert!((0.2..2.0).contains(&upper), "{id:?}: {upper}");
        });
    }

    #[test]
    fn no_bass_adds_a_third_or_a_seventh_to_the_chord() {
        // The fifth harmonic is a major third, also under a minor chord, and the seventh lies a
        // third of a semitone below a minor seventh. The ear is about 20 dB more sensitive there
        // than at the note itself.
        each(InstrumentSet::all_for(Element::Bass).iter(), |id| {
            let mut player = Player::new(id);
            player.press(38);
            player.play(0.05);
            let heard = player.play(0.5);
            let [third, seventh] = [5.0, 7.0].map(|n| heard.amplitude(n * D) / heard.amplitude(D));
            println!("{id:?}: {third:.3} {seventh:.3}");
            assert!(third < 0.1 && seventh < 0.04, "{id:?}: {third} {seventh}");
        });
    }

    #[test]
    fn plucked_basses_are_soon_at_their_height() {
        let plucked = InstrumentSet::all_for(Element::Bass).iter();
        let plucked = plucked.filter(|id| id.definition().profile.sustain <= 0.0);
        each(plucked, |id| {
            let mut player = Player::new(id);
            player.press(38);
            let heard = player.play(1.0);
            let nearly = heard.peak() * 0.9;
            let there = heard.left.iter().position(|sample| sample.abs() > nearly);
            let seconds = there.expect("it has a peak") as f32 / SAMPLE_RATE as f32;
            println!("{id:?}: {seconds:.3} s");
            assert!(seconds < 0.1, "{id:?}: {seconds} s");
        });
    }

    #[test]
    fn overtones_of_sub_and_hollow_come_and_go_over_a_steady_note() {
        for (id, overtone) in [(InstrumentId::Sub, 2.0), (InstrumentId::Hollow, 3.0)] {
            let mut player = Player::new(id);
            player.press(38);
            player.play(10.0);
            let levels: Vec<_> = (0..60)
                .map(|_| {
                    let heard = player.play(1.0);
                    [1.0, overtone].map(|n| heard.amplitude(n * D))
                })
                .collect();
            let range = |place: usize| {
                let levels = levels.iter().map(|level| level[place]);
                let low = levels.clone().fold(f32::MAX, f32::min);
                20.0 * (levels.fold(0.0, f32::max) / low).log10()
            };
            let [note, overtone] = [0, 1].map(range);
            println!("{id:?}: {note:.2} dB, overtone {overtone:.1} dB");
            assert!(note < 0.1, "{id:?}: {note} dB");
            assert!((3.0..12.0).contains(&overtone), "{id:?}: {overtone} dB");
        }
    }
}
