//! Building blocks for sound, shared by instruments and effects.

mod decaying_sines;

pub(crate) use decaying_sines::DecayingSines;

/// Adds four lanes, in an order that suits vector instructions.
fn sum(lanes: [f32; 4]) -> f32 {
    (lanes[0] + lanes[2]) + (lanes[1] + lanes[3])
}
