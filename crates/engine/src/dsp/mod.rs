//! Building blocks for sound, shared by instruments and effects.
//!
//! Each block is a plain struct whose state can be serialized, or a function without state. None
//! allocates memory, except for tables that are computed once before anything plays, and none knows
//! about notes, harmony, controls or the mixer. Where a kind of block has several implementations,
//! each says what is particular about its sound and its cost.
//!
//! Blocks that compute several values side by side do so in fixed arrays, so that the compiler can
//! use vector instructions. Where it does not, they use the types in [`vector`].

mod compact;
mod curve;
mod decaying_sines;
mod envelope;
mod fixed_delay;
mod glide;
mod half_rate;
mod ladder;
mod low_pass_response;
mod low_rate;
mod noise;
mod pickup;
mod placed_sines;
mod resampler;
mod resonators;
mod sine;
mod sines;
mod state_variable;
mod stereo;
mod swells;
mod vector;
mod waves;

pub(crate) use compact::Compact;
pub(crate) use curve::{Curve, SlowHighPass};
pub(crate) use decaying_sines::DecayingSines;
pub(crate) use envelope::{Adsr, Envelope};
pub(crate) use fixed_delay::{FixedDelay, StereoDelay};
pub(crate) use glide::Glide;
pub(crate) use half_rate::{HALF_BLOCK, HALF_RATE, HalfBlock, HalfRate};
pub(crate) use ladder::{Ladder, LadderSetting, VOICES};
pub(crate) use low_pass_response::LowPassResponse;
pub(crate) use low_rate::{LOW_RATE, LowRate};
pub(crate) use noise::{LowPasses, WhiteNoise};
pub(crate) use pickup::Pickup;
pub(crate) use placed_sines::{Place, PlacedSines};
pub(crate) use resampler::Resampler;
pub(crate) use resonators::{BANDS, Resonators, Tuning};
pub(crate) use sine::sine;
pub(crate) use sines::{COMPANIONS, LANES, Levels, SineStacks};
pub(crate) use state_variable::{FLAT, StateVariable, TwoSamples, both, warped};
pub(crate) use stereo::{centre_and_side, side, spread, width_at};
pub(crate) use swells::Swells;
pub(crate) use vector::{Four, Pair};
pub(crate) use waves::{Oscillator, Tone, WAVES};

/// Turns even progress from 0 to 1 into one that starts and ends gently.
pub(crate) fn ease(progress: f32) -> f32 {
    progress * progress * (3.0 - 2.0 * progress)
}

/// Adds four lanes, in an order that suits vector instructions.
fn sum(lanes: [f32; 4]) -> f32 {
    (lanes[0] + lanes[2]) + (lanes[1] + lanes[3])
}
