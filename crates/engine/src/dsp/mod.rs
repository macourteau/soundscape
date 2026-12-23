//! Building blocks for sound, shared by instruments and effects.
//!
//! They work on numbers alone and know nothing of music, controls, instruments or the mixer.
//! Their state can be written to a snapshot, and they allocate no memory.

pub(crate) mod resonators;
