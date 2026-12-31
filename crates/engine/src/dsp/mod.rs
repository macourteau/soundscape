//! Building blocks for sound, shared by the instruments.
//!
//! Each block is a plain struct whose state can be serialized, or a function without state. None
//! allocates memory, except for tables that are computed once before anything plays, and none knows
//! about notes, harmony or controls. Where a kind of block has several implementations,
//! each says what is particular about its sound and its cost.
//!
//! Blocks that compute several values side by side do so in fixed arrays, so that the compiler can
//! use vector instructions. Where it does not, they use the types in [`vector`].

use std::f32::consts::TAU;

use crate::audio::Rate;

mod decaying_sines;
mod envelope;
mod glide;
mod ladder;
mod low_pass_response;
mod noise;
mod pickup;
mod placed_sines;
mod sine;
mod state_variable;
mod stereo;
mod swells;
mod vector;
mod waves;

pub(crate) use decaying_sines::DecayingSines;
pub(crate) use envelope::{Adsr, Envelope};
pub use glide::Glide;
pub(crate) use ladder::{Ladder, LadderSetting, VOICES};
pub(crate) use low_pass_response::LowPassResponse;
pub(crate) use noise::{LowPasses, WhiteNoise};
pub(crate) use pickup::Pickup;
pub(crate) use placed_sines::{Place, PlacedSines};
pub(crate) use sine::sine;
pub(crate) use state_variable::{FLAT, StateVariable, TwoSamples, both, warped};
pub(crate) use stereo::spread;
pub(crate) use swells::Swells;
pub(crate) use vector::Pair;
pub(crate) use waves::{Oscillator, Tone, WAVES};

/// Share of the remaining distance that a low-pass stage covers per sample.
pub(crate) fn step(corner: f32, rate: Rate) -> f32 {
    1.0 - (-TAU * corner / rate.hertz() as f32).exp()
}

/// Turns even progress from 0 to 1 into one that starts and ends gently.
pub(crate) fn ease(progress: f32) -> f32 {
    progress * progress * (3.0 - 2.0 * progress)
}

/// Adds four lanes, in an order that suits vector instructions.
fn sum(lanes: [f32; 4]) -> f32 {
    (lanes[0] + lanes[2]) + (lanes[1] + lanes[3])
}
