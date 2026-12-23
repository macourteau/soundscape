//! Building blocks for sound, shared by instruments and effects.
//!
//! Each block is a plain struct whose state can be serialized, or a function without state. None
//! allocates memory, and none knows about notes, harmony, controls or the mixer. Where a kind of
//! block has several implementations, each says what is particular about its sound and its cost.
//!
//! Blocks that compute several values side by side do so in fixed arrays, so that the compiler can
//! use vector instructions.

mod decaying_sines;
mod envelope;
mod glide;
mod low_pass_response;
mod noise;
mod resonators;
mod sines;
mod stereo;
mod swells;

pub(crate) use decaying_sines::DecayingSines;
pub(crate) use envelope::{Adsr, Envelope};
pub(crate) use glide::Glide;
pub(crate) use low_pass_response::LowPassResponse;
pub(crate) use noise::white;
pub(crate) use resonators::{BANDS, Resonators, Tuning};
pub(crate) use sines::{LANES, SinePairs};
pub(crate) use stereo::spread;
pub(crate) use swells::Swells;

/// Adds four lanes, in an order that suits vector instructions.
fn sum(lanes: [f32; 4]) -> f32 {
    (lanes[0] + lanes[2]) + (lanes[1] + lanes[3])
}
