//! What the parameters of the nodes are for a profile.
//!
//! The nodes of Tonemill make each note equally loud, whatever its partials are and however little the
//! high cut leaves of them. In a profile, the first partial of a note has a level of its own, and a
//! darker sound is a quieter one. [`loudness`] is the difference.
//!
//! Some factors make up for other differences between the nodes and the instruments for which the
//! profiles were made. They were fitted to recordings of the same notes from those instruments, which
//! were in this repository up to version 0.4.0: levels to their loudness, and times to their
//! envelopes.

use std::f32::consts::{FRAC_PI_2, SQRT_2};

use soundscape_engine::{
    element::Element,
    instruments::{Partial, Profile, same_ratio},
};
use tonemill::{
    nodes::{additive, noise, tuned_noise},
    parameter::Key,
    unit::{Decibels, Hertz, Octaves, Plain, Ratio, Seconds, Semitones, Unit},
};

use super::FOLLOWS;

/// The bands of tuned noise that are air, and as many that ring, in the partials of a profile.
const BANDS: usize = 4;

/// The peak of a note of the nodes, whose level is 0 dB.
const NOTE: f32 = 0.06;

/// The highest level in decibels that the nodes take.
const LOUDEST: f32 = 12.0;

/// One number for a parameter.
#[derive(Debug, Clone, Copy)]
pub(super) struct Value {
    pub(super) name: &'static str,
    pub(super) place: u32,
    pub(super) number: f32,
    pub(super) unit: Unit,
}

/// Names the value of a parameter by its key, which knows the unit.
trait Is {
    fn is(self, number: f32) -> Value;
}

macro_rules! units {
    ($($unit:ident),*) => {
        $(impl Is for Key<$unit> {
            fn is(self, number: f32) -> Value {
                Value { name: self.name(), place: self.place(), number, unit: Unit::$unit }
            }
        })*
    };
}
units!(Decibels, Hertz, Octaves, Plain, Ratio, Seconds, Semitones);

/// Those of noise that has come so far, from 0 to 1.
pub(super) fn noise(profile: &Profile, presence: f32) -> Vec<Value> {
    /// Decibels per octave for a slope of 1.
    const SLOPE: f32 = -6.02;
    vec![
        noise::COLOUR.is(SLOPE * profile.slope),
        // Below that there is only rumble.
        noise::LOW_CUT.is(70.0),
        noise::HIGH_CUT.is(profile.cutoff),
        noise::WIDTH.is(profile.width),
        noise::MOVEMENT.is(profile.motion),
        noise::MOVEMENT_TIME.is(profile.motion_time.max(1.0)),
        noise::LEVEL.is(decibels(profile.level * presence)),
    ]
}

/// Those of tuned noise whose high cut is so many octaves further open.
pub(super) fn tuned_noise(profile: &Profile, opening: f32) -> Vec<Value> {
    /// How loud a wide band is next to one that rings. Fitted to _Airy_ and _Night air_.
    const AIR: f32 = 0.84;
    /// How loud bands of noise are next to tones with the same peak. Fitted to _Glassy_, _Aeolian_ and
    /// _Frost_.
    const NOISE: f32 = 0.63;

    // The node has one row of bands. Where air turns into tones, each band turns into the one at the
    // same place.
    let (air, rings) = profile.partials[..2 * BANDS].split_at(BANDS);
    let bands: [Partial; BANDS] = std::array::from_fn(|band| {
        let (mut air, rings) = (air[band], rings[band]);
        air.level *= AIR;
        let level = if air.is_heard() && rings.is_heard() && !same_ratio(air.ratio, rings.ratio) {
            // One is silent before the other one takes its place.
            (air.level - rings.level).abs()
        } else {
            air.level.hypot(rings.level)
        };
        let louder = if air.level > rings.level { air } else { rings };
        Partial { level, ..louder }
    });
    let power = |bands: &[Partial]| bands.iter().map(|band| band.level.powi(2)).sum::<f32>();
    let ringing = power(rings).sqrt().atan2(power(air).sqrt()) / FRAC_PI_2;
    let cutoff = profile.cutoff * opening.exp2();
    let strongest = strongest(&bands);
    let bands_of_node = bands.iter().zip(0..).flat_map(|(band, place)| {
        // A band that nobody hears has no ratio.
        let semitones = 12.0 * band.ratio.max(0.25).log2();
        [
            tuned_noise::BAND_TUNING.at(place).is(semitones.round()),
            tuned_noise::BAND_LEVEL
                .at(place)
                .is(decibels(band.level / strongest)),
        ]
    });
    // The cut lets more of it through the further it is open, but the hiss belongs to the instrument
    // and not to its brightness.
    let hiss = (profile.air * (-2.0 * opening).exp2()).min(1.0);
    let level = NOISE
        * profile.level
        * loudness(&bands, 300.0, [cutoff, FLAT], 0.0)
        * swells(profile.motion)
        * swells(profile.gusts);
    let others = [
        tuned_noise::RINGING.is(ringing),
        tuned_noise::BANDWIDTH.is(80.0),
        tuned_noise::HIGH_CUT.is(cutoff),
        tuned_noise::HISS.is(decibels(hiss)),
        tuned_noise::MOVEMENT.is(profile.motion),
        tuned_noise::GUSTS.is(profile.gusts),
        tuned_noise::MOVEMENT_TIME.is(profile.motion_time),
        tuned_noise::WIDTH.is(profile.width),
        tuned_noise::ATTACK.is(FOLLOWS[0]),
        tuned_noise::VELOCITY_TO_LEVEL.is(0.0),
        tuned_noise::LEVEL.is(decibels(level / NOTE).min(LOUDEST)),
    ];
    bands_of_node.chain(others).collect()
}

/// Those of an instrument made of partials whose high cut is so many octaves further open.
pub(super) fn partials(profile: &Profile, element: Element, opening: f32) -> Vec<Value> {
    /// Octaves that the high cut is open further at the start of a slow bass note.
    const ACCENT: f32 = 0.7;
    /// The attack in seconds from which on a note gets the whole accent. A quick one is one by itself.
    const SOFT: f32 = 0.1;
    /// How loud the noise of a finger is. Fitted to the plucked basses.
    const FINGER: f32 = 1.33;
    /// How long the filter of the node sweeps for the same way. Fitted to the basses.
    const SWEEPS: f32 = 1.5;
    /// The fall by 60 dB as a natural logarithm.
    const FALL: f32 = 6.907_755;
    /// Seconds in which a partial falls that is not damped.
    const ENDLESS: f32 = 1_000.0;

    let cutoff = profile.cutoff * opening.exp2();
    let strongest = strongest(&profile.partials);
    let partials = profile
        .partials
        .iter()
        .zip(0..)
        .flat_map(|(partial, place)| {
            let fades = (FALL / partial.damping.max(FALL / ENDLESS)).min(ENDLESS);
            [
                // A partial that nobody hears has no ratio.
                additive::PARTIAL_PITCH
                    .at(place)
                    .is(partial.ratio.max(0.25)),
                additive::PARTIAL_LEVEL
                    .at(place)
                    .is(decibels(partial.level / strongest)),
                additive::PARTIAL_DECAY.at(place).is(fades),
            ]
        });

    let [attack, decay] = attack_and_decay(profile);
    // Notes of a bass follow each other without a gap. The accent tells one from the one before.
    let accent = match element {
        Element::Bass => ACCENT * (profile.attack / SOFT).min(1.0),
        _ => 0.0,
    };
    let level =
        profile.level * beside_first(profile, opening, middle(element)) * swells(profile.motion);
    let others = [
        additive::DETUNE.is(profile.detune),
        additive::UNISON.is(profile.unison.amount),
        additive::UNISON_TIME.is(profile.unison.opening.max(1.0)),
        additive::BREATH.is(profile.air),
        additive::PULSE.is(profile.narrowing),
        additive::TOUCH.is(decibels(FINGER * profile.finger)),
        additive::HIGH_CUT.is(cutoff.clamp(20.0, 40_000.0)),
        additive::RESONANCE.is(decibels(profile.resonance * SQRT_2).clamp(0.0, 18.0)),
        additive::SWEEP.is(profile.sweep + accent),
        additive::SWEEP_TIME.is(SWEEPS * profile.sweep_time),
        additive::MOVEMENT.is(profile.motion),
        additive::MOVEMENT_TIME.is(profile.motion_time),
        additive::WIDTH.is(profile.width),
        additive::ATTACK.is(attack),
        additive::DECAY.is(decay),
        additive::SUSTAIN.is(profile.sustain),
        additive::VELOCITY_TO_LEVEL.is(SOFTEST),
        additive::LEVEL.is((decibels(level / NOTE) + LOUDER).min(LOUDEST)),
    ];
    partials.chain(others).collect()
}

/// The decibels between the softest and the loudest note of the nodes of partials.
const SOFTEST: f32 = 24.0;

/// So many of them are left for notes that have to be louder than one at full velocity.
const LOUDER: f32 = 4.0;

/// The velocity from 0 to 1 that gives a note of partials its loudness. It is the way to tell the node
/// how loud a single note is.
pub(super) fn velocity(
    profile: &Profile,
    element: Element,
    opening: f32,
    hertz: f32,
    velocity: f32,
) -> f32 {
    /// How much softer a note without any velocity is, in decibels.
    const SOFTER: f32 = 12.0;
    let [here, middle] =
        [hertz, middle(element)].map(|hertz| beside_first(profile, opening, hertz));
    let louder = decibels(here / middle) - SOFTER * (1.0 - velocity);
    (1.0 + (louder - LOUDER) / SOFTEST).clamp(0.0, 1.0)
}

/// The middle in hertz of what an element plays.
fn middle(element: Element) -> f32 {
    match element {
        Element::Bass => 65.0,
        Element::Drone => 120.0,
        _ => 300.0,
    }
}

/// How loud a note at this pitch is next to its first partial.
fn beside_first(profile: &Profile, opening: f32, hertz: f32) -> f32 {
    let filter = [profile.cutoff * opening.exp2(), profile.resonance];
    let first = behind(filter, profile.partials[0].ratio * hertz);
    loudness(&profile.partials, hertz, filter, profile.air) / first
}

/// The seconds in which a released note of partials falls by 60 dB. In a profile it is nearly silent
/// at the end of the release. The factor is fitted to drones and pads.
pub(super) fn release(profile: &Profile) -> f32 {
    1.75 * profile.release
}

/// The seconds in which a note comes, and in which it falls to its sustained level.
///
/// In a profile a note rises like a spring that is let go, and in the node in a straight line. One that
/// does not swell goes on rising for a while when it begins to fall, unless it is plucked. The factors
/// are fitted to drones and pads for a note that swells, and otherwise to the basses.
fn attack_and_decay(profile: &Profile) -> [f32; 2] {
    /// The attack in seconds from which on a note swells.
    const SWELLS: f32 = 1.0;
    if profile.attack >= SWELLS {
        return [1.55 * profile.attack, profile.decay];
    }
    let held = 1.0 - profile.pluck;
    let rises = 0.055 * profile.decay * (1.0 - profile.sustain) * held;
    [profile.attack + rises, (1.0 + 0.75 * held) * profile.decay]
}

/// A gain in decibels.
fn decibels(gain: f32) -> f32 {
    if gain > 1e-5 {
        20.0 * gain.log10()
    } else {
        f32::NEG_INFINITY
    }
}

fn strongest(partials: &[Partial]) -> f32 {
    let levels = partials.iter().map(|partial| partial.level);
    levels.fold(f32::MIN_POSITIVE, f32::max)
}

/// The root of the mean power of something that swells and fades this far, from 0 to 1.
fn swells(motion: f32) -> f32 {
    (1.0 - 0.5 * motion).hypot(motion / 8_f32.sqrt())
}

/// The highest resonance without a peak at the cutoff.
const FLAT: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// What a high cut with a cutoff and a resonance leaves of a tone.
fn behind([cutoff, resonance]: [f32; 2], hertz: f32) -> f32 {
    let squared = (hertz / cutoff).powi(2);
    ((1.0 - squared).powi(2) + squared / resonance.powi(2))
        .sqrt()
        .recip()
}

/// How loud a note at this pitch is behind a high cut, as the nodes count it.
fn loudness(partials: &[Partial], hertz: f32, filter: [f32; 2], air: f32) -> f32 {
    /// So many partials have breath.
    const BREATHE: usize = 4;
    let powers = partials.iter().enumerate().map(|(place, partial)| {
        let hertz = partial.ratio * hertz;
        // Low tones count less.
        let counts = (hertz / (hertz + 80.0)).max(0.25);
        let breath = if place < BREATHE { air } else { 0.0 };
        (partial.level * behind(filter, hertz) * counts).powi(2) * (1.0 + breath * breath)
    });
    (0.5 * powers.sum::<f32>()).sqrt()
}
