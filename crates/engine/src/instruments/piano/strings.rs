//! The strings of one key: how they are built and tuned, how the hammer sets them in motion, and
//! how they hand their motion to the soundboard and to each other.
//!
//! Most numbers are those of measured pianos. Decision 286 of the design names the sources, and says
//! which numbers were not checked against theirs.

use std::{
    array,
    f32::consts::{PI, TAU},
};

use super::{super::profile::Case, choice};

/// How many partials a note has at most.
pub(super) const PARTIALS: usize = 16;

/// Partials that move under the hammer. The upper ones are not heard, but the string would be too
/// stiff without them.
const MOVING: usize = 32;
type Moving = [f32; MOVING];

/// Steps per second in which the stroke is computed. It is the same at every sample rate, so the
/// sound is too.
const STEPS: f32 = 96_000.0;

/// No hammer stays longer at the string, in steps.
const LONGEST: usize = 1200;

/// The hammer has left for good when it has been away for this many steps.
const AWAY: usize = 60;

/// Middle C, for which most of the numbers are given.
const MIDDLE: f32 = 60.0;

/// Steel: stiffness (Young's modulus) in pascals and density in kilograms per cubic metre.
const YOUNG: f32 = 2.0e11;
const DENSITY: f32 = 7850.0;

/// One of the strings of a key. All of them are the same.
#[derive(Debug, Clone, Copy)]
pub(super) struct Strings {
    /// The key, as a MIDI note number.
    key: u8,
    /// Frequency of the first partial.
    hertz: f32,
    /// How far stiffness raises the upper partials (B).
    stiffness: f32,
    /// Mass of one string in kilograms.
    mass: f32,
}

/// How far stiffness raises the partials of a key: B in `f(n) = n f √(1 + B n²)`.
///
/// Two straight lines on a logarithmic scale, one for the treble and one for the wound strings of
/// the bass.
fn stiffness(key: f32, size: f32) -> f32 {
    treble_stiffness(key, size) + bass_stiffness(key)
}

fn treble_stiffness(key: f32, size: f32) -> f32 {
    let at_middle = 3.4e-4 + (3.2e-4 - 3.4e-4) * size;
    at_middle * ((key - MIDDLE) * treble_slope(size)).exp()
}

fn treble_slope(size: f32) -> f32 {
    0.084 + (0.0945 - 0.084) * size
}

const BASS_SLOPE: f32 = -0.0847;

fn bass_stiffness(key: f32) -> f32 {
    (BASS_SLOPE * key - 5.82).exp()
}

/// How many cents a tuner sets a key above equal temperament.
///
/// An octave sounds clean when a partial of its lower note meets one of the upper note. Stiffness
/// raises the partials, so every octave has to be a little too wide. Tuners choose between the
/// second partial of the lower note with the first one of the upper note, and the fourth with the
/// second one, which makes octaves wider still. This is the curve for the first choice, because
/// with the other one, octaves flutter against instruments that are tuned exactly. The A of 440 Hz
/// stays where it is.
pub(super) fn stretch(key: u8, size: f32) -> f32 {
    /// Beyond this the approximation for small stiffness no longer holds.
    const MOST: f32 = 30.0;
    /// Cents in a factor of e.
    const CENTS: f32 = 1731.234;
    // For small B the second partial is too high by a share of 1.5 B. A curve that grows by a
    // constant factor per octave has these steps if it is itself this many times B.
    let factor = |slope: f32| CENTS * 1.5 / ((12.0 * slope).exp() - 1.0);
    let [treble, bass] = [factor(treble_slope(size)), factor(BASS_SLOPE)];
    let curve = |key: f32| treble * treble_stiffness(key, size) + bass * bass_stiffness(key);
    (curve(key.into()) - curve(69.0)).clamp(-MOST, MOST)
}

/// One of the two tones that make up a partial.
#[derive(Debug, Clone, Copy)]
pub(super) struct Tone {
    /// Its start as a point on a circle, as a share of the partial.
    pub(super) start: [f32; 2],
    /// Distance from the frequency of the partial, in hertz.
    pub(super) offset: f32,
    /// How fast it fades, in nepers per second.
    pub(super) damping: f32,
}

impl Strings {
    /// Those of a key, for a first partial at `hertz`.
    pub(super) fn new(key: u8, hertz: f32, case: &Case) -> Self {
        let place = f32::from(key);
        let stiffness = stiffness(place, case.size);
        let diameter = (1.09e-3 - 0.09e-3 * case.size) * ((MIDDLE - place) / 60.0).exp2();
        // The length at which a string of this diameter has the stiffness at its pitch.
        let length =
            PI * PI * YOUNG * diameter * diameter / (64.0 * DENSITY * stiffness * hertz * hertz);
        let length = length.sqrt().sqrt();
        Self {
            key,
            hertz,
            stiffness,
            mass: DENSITY * PI / 4.0 * diameter * diameter * length,
        }
    }

    /// Frequency of a partial, counted from 1, as a multiple of the first one.
    pub(super) fn ratio(&self, partial: usize) -> f32 {
        let n = partial as f32;
        n * ((1.0 + self.stiffness * n * n) / (1.0 + self.stiffness)).sqrt()
    }

    /// Where the hammer strikes, as a share of the length. Partials that have a node there are
    /// missing. An eighth of the string is usual, and less in the highest octaves.
    fn struck_at(&self) -> f32 {
        0.12 - f32::from(self.key.saturating_sub(76)) * 0.0018
    }

    /// How strongly each partial pulls at the bridge after a stroke at some speed, in metres per
    /// second.
    ///
    /// The hammer is a small mass behind a spring of felt that gets stiffer the more it is
    /// compressed. The string throws it back within milliseconds. At a higher speed the felt is
    /// stiffer and the contact shorter, which is why a loud note is brighter.
    pub(super) fn strike(&self, speed: f32, felt: f32) -> [f32; PARTIALS] {
        let above = f32::from(self.key) - MIDDLE;
        // For a single string: three of them share a hammer.
        let hammer = 2.97e-3 * (-above / 48.0).exp2();
        let bend = 2.5 + above / 72.0;
        // Softer than in most measured pianos, as for a quiet room. Another layer of felt makes the
        // spring softer still.
        let spring = 1.6e9 * (0.15 * above - 3.0 * felt).exp();

        let turn: [f32; MOVING] = array::from_fn(|index| {
            let hertz = self.hertz * self.ratio(index + 1);
            // What moves faster than the steps can follow stands still.
            if hertz < 0.2 * STEPS {
                TAU * hertz
            } else {
                0.0
            }
        });
        let (sin, cos): (Moving, Moving) = (
            turn.map(|turn| (turn / STEPS).sin()),
            turn.map(|turn| (turn / STEPS).cos()),
        );
        let shape: Moving = array::from_fn(|index| {
            if turn[index] > 0.0 {
                ((index + 1) as f32 * PI * self.struck_at()).sin()
            } else {
                0.0
            }
        });
        let push: Moving =
            array::from_fn(|index| shape[index] / (self.mass / 2.0) / turn[index].max(1.0) / STEPS);

        let mut place = [0.0; MOVING];
        let mut motion = [0.0; MOVING];
        let (mut hammer_place, mut hammer_speed) = (0.0, speed);
        let mut away = 0;
        for _ in 0..LONGEST {
            let mut under = [0.0; 4];
            for (index, (place, weight)) in place.iter().zip(&shape).enumerate() {
                under[index % 4] += place * weight;
            }
            let pressed = hammer_place - under.iter().sum::<f32>();
            let force = if pressed > 0.0 {
                away = 0;
                spring * pressed.powf(bend)
            } else {
                away += 1;
                0.0
            };
            if away > AWAY {
                break;
            }
            hammer_speed -= force / hammer / STEPS;
            hammer_place += hammer_speed / STEPS;
            for index in 0..MOVING {
                let moved = motion[index] + force * push[index];
                let from = place[index];
                place[index] = from * cos[index] + moved * sin[index];
                motion[index] = moved * cos[index] - from * sin[index];
            }
        }
        // The pull at the bridge grows with the slope of the string, so with the partial's number.
        array::from_fn(|index| {
            let size = place[index].hypot(motion[index]) * (index + 1) as f32;
            size * shape[index].signum()
        })
    }

    /// The tones of a partial: a strong one that fades quickly, and a weak one that stays.
    ///
    /// The strings of a key are never tuned exactly alike. At first they swing together and pull
    /// hard at the bridge, which takes their energy. As they drift apart their pulls cancel, the
    /// bridge comes to rest and what is left rings for long. This is the exact solution for two
    /// strings on one bridge, of which each alone would lose `bridge` nepers per second to it.
    /// `apart` is the distance of their tunings in hertz, for the first partial.
    pub(super) fn tones(&self, partial: usize, bridge: f32, apart: f32) -> [Tone; 2] {
        /// Faster beats than this, in hertz, would be heard as a flutter.
        const FASTEST: f32 = 2.0;
        let hertz = self.hertz * self.ratio(partial);
        // Losses in the string itself and to the air.
        let own = 0.35 + 2.0e-7 * hertz * hertz;
        // A hammer never hits all strings equally.
        let uneven = 0.4 + 0.3 * (choice(self.key, partial, "uneven") - 0.5).abs();
        let half = PI * apart * partial as f32;
        let half = half.min(bridge.hypot(PI * FASTEST));

        let square = bridge * bridge - half * half;
        let root = square.abs().sqrt().max(0.2 * bridge);
        if square > 0.0 {
            // The long tone would start against the quick one. An echo of the note would then take
            // it away when it arrives, and the two would cancel for a moment about a second after
            // the strike. So it is as strong as it should be, but starts with the quick one.
            let long = ((root - bridge) / (2.0 * root)).hypot(half * uneven / (2.0 * root));
            return [
                Tone {
                    start: [1.0 - long, 0.0],
                    offset: 0.0,
                    damping: own + bridge + root,
                },
                Tone {
                    start: [long, 0.0],
                    offset: 0.0,
                    damping: own + bridge - root,
                },
            ];
        }
        // Strings that are further apart beat instead.
        let start = [0.5 + half * uneven / (2.0 * root), bridge / (2.0 * root)];
        let damping = own + bridge;
        [
            Tone {
                start: [1.0 - start[0], -start[1]],
                offset: -root / TAU,
                damping,
            },
            Tone {
                start,
                offset: root / TAU,
                damping,
            },
        ]
    }
}
