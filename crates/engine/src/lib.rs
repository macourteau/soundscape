//! Generates endless ambient music.
//!
//! Given a seed and control changes, [`Engine`] produces blocks of audio and the events behind
//! them. It has no clock and makes no system or browser calls, so the same seed and changes always
//! give the same sound.
//!
//! Inside, a [`Composition`] writes timed [events](event) with the [`composer`], and the [`mixer`]
//! turns them into sound with [`instruments`] and [`effects`]. A composition can also be used without
//! the engine, by whatever else plays its events.

pub mod audio;
pub mod chance;
pub mod composer;
mod composition;
mod dsp;
pub mod echo;
pub mod effects;
pub mod element;
mod engine;
pub mod event;
#[cfg(test)]
mod faults;
pub mod harmony;
pub mod instruments;
pub mod mixer;
mod music;
mod playing;
pub mod scenes;
#[cfg(test)]
mod test_sound;
pub mod time;
mod transport;

pub use composition::{Composition, WrittenBlock};
pub use engine::{Engine, Snapshot, SnapshotError};
pub use music::Music;
pub use playing::Playing;
pub use transport::Transport;
