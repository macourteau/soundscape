//! Building blocks for sound, shared by instruments and effects.
//!
//! They work on numbers alone and know nothing of music, controls, instruments or the mixer.
//! Their state can be written to a snapshot, and they allocate no memory while running.

pub(crate) mod fixed_delay;
pub(crate) mod half_rate;
pub(crate) mod state_variable;
