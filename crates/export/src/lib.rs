//! Saves a stretch of a timeline: as a mix, as separate stems and as MIDI.
//!
//! An [`Export`] goes on with a performer from the start of the stretch and writes as it goes, so audio of
//! any length needs little memory. It writes to a [`Storage`], which can be a folder or a browser's
//! private files. A [`Recording`] writes audio that was played already to the same kind of place.

mod envelope;
mod export;
mod midi;
mod recording;
mod storage;
mod wav;

pub use export::{Contents, Export, Finished, Manner, direct};
pub use recording::Recording;
pub use storage::Storage;

use std::fmt::Debug;

/// The name of an element or instrument as lower-case words: `TunedNoise` is "tuned noise".
fn words(name: impl Debug) -> String {
    let mut words = String::new();
    for letter in format!("{name:?}").chars() {
        if letter.is_uppercase() && !words.is_empty() {
            words.push(' ');
        }
        words.extend(letter.to_lowercase());
    }
    words
}

// Lets the tests inside the crate use the helpers of those outside it.
#[cfg(test)]
extern crate self as soundscape_export;
#[cfg(test)]
#[path = "../tests/common/memory.rs"]
mod memory;
#[cfg(test)]
#[path = "../tests/common/score.rs"]
mod score;
