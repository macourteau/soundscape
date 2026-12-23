//! The parts that hold long notes: noise, tuned noise, drone and pads.

use serde::{Deserialize, Serialize};

use super::{
    plan::Step,
    stage::{Held, Stage},
    voicing::VOICES,
};
use crate::{
    element::Element,
    event::Velocity,
    harmony::Pitch,
    time::{SampleTime, seconds},
};

/// Held notes are played at the strength that instruments are balanced for.
const STRENGTH: Velocity = Velocity(100);

/// The pitch written for elements without one.
const UNPITCHED: Pitch = Pitch(60);

/// The bass owns every pitch below this one while it plays: C3, 131 Hz.
pub(super) const LOW_RANGE_ENDS: Pitch = Pitch(48);

/// The root of the drone is within the octave above this pitch while there is no bass: C2, 65 Hz.
const LOWEST_DRONE: Pitch = Pitch(36);

/// How long before a chord change the pads let go of the voice that moves, so that it does not
/// blur with its successor.
const BREATH: u64 = seconds(2);

/// Time between two voices of the pads that change their instrument. A voice that moves to another
/// note does so earlier.
const VOICE_BY_VOICE: u64 = seconds(20);

/// Chords between two occasions for the drone to swap its fifth and octave.
const DRONE_CHORDS: u64 = 5;

/// The elements that hold notes.
const ELEMENTS: [Element; 4] = [
    Element::Noise,
    Element::TunedNoise,
    Element::Drone,
    Element::Pads,
];

/// The notes that each of [`ELEMENTS`] holds, by voice.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct HeldParts([[Option<Held>; VOICES]; ELEMENTS.len()]);

impl HeldParts {
    pub(super) fn play(&mut self, stage: &mut Stage<'_>) {
        let start = stage.now.time();
        let harmony = stage.harmony;
        for (element, voices) in ELEMENTS.into_iter().zip(&mut self.0) {
            let mut wanted = wanted(stage, element, harmony.current());
            let next = harmony.upcoming();
            if element == Element::Pads && next.start - start <= BREATH {
                for (voice, pitch) in wanted.iter_mut().zip(next.voicing.voices) {
                    *voice = voice.filter(|&held| held == pitch);
                }
            }
            hold(voices, wanted, start, stage, element);
            if let Some(step) = harmony.change_in(stage.now) {
                let wanted = self::wanted(stage, element, step);
                hold(voices, wanted, step.start, stage, element);
            }
        }
    }
}

/// What the voices of an element should be holding during a chord.
fn wanted(stage: &Stage<'_>, element: Element, step: &Step) -> [Option<Pitch>; VOICES] {
    match element {
        _ if !stage.plays(element) => [None; VOICES],
        Element::Drone => {
            let (root, upper) = drone(stage, step);
            [Some(root), upper, None, None]
        }
        Element::Pads => step.voicing.voices.map(Some),
        // An instrument for tuned noise follows the chord by itself.
        _ => [Some(UNPITCHED), None, None, None],
    }
}

/// The root of the chord, with its fifth or octave above where the chord has room for one.
fn drone(stage: &Stage<'_>, step: &Step) -> (Pitch, Option<Pitch>) {
    let floor = if stage.plays(Element::Bass) {
        LOW_RANGE_ENDS
    } else {
        LOWEST_DRONE
    };
    let root = step.voicing.root.at_or_above(floor);
    let slot = step.index / DRONE_CHORDS;
    let mut uppers = [root.up(7), root.up(12)];
    uppers.rotate_left(stage.chance.choose(Element::Drone, slot, "upper", 2) as usize);
    let tones = step.voicing.open_tones();
    let upper = uppers
        .into_iter()
        .find(|upper| tones.contains(upper.class()));
    (root, upper)
}

/// Changes what the voices hold to what is wanted. A voice whose pitch stays goes on.
fn hold(
    voices: &mut [Option<Held>; VOICES],
    wanted: [Option<Pitch>; VOICES],
    time: SampleTime,
    stage: &mut Stage<'_>,
    element: Element,
) {
    let part = stage.cast.part(element).copied();
    let mut turns = (0..).map(|voice| voice * VOICE_BY_VOICE);
    for (voice, wanted) in voices.iter_mut().zip(wanted) {
        // Pads change their instrument one voice at a time.
        let turn = turns.next().filter(|_| element == Element::Pads);
        let stays = |held: &Held| {
            Some(held.pitch) == wanted
                && part.is_some_and(|part| {
                    let waits = turn.is_some_and(|turn| time < part.since + turn);
                    part.includes(held.instrument) || waits && part.follows(held.instrument)
                })
        };
        if let Some(leaving) = voice.take_if(|held| !stays(held)) {
            stage.release(time, element, leaving);
        }
        if voice.is_none()
            && let Some(pitch) = wanted
        {
            *voice = stage.start(time, element, pitch, STRENGTH);
        }
    }
}
