//! Generates endless ambient music.
//!
//! Given a seed and control changes, [`Engine`] produces blocks of audio and the events behind
//! them. It has no clock and makes no system or browser calls, so the same seed and changes always
//! give the same sound.
//!
//! Inside, the [`composer`] writes timed [events](event) and the [`mixer`] turns them into sound
//! with [`instruments`] and [`effects`]. The two share nothing but the events.

pub mod audio;
pub mod chance;
pub mod composer;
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

pub use engine::{Engine, Snapshot, SnapshotError};
pub use music::Music;
pub use playing::Playing;
pub use transport::Transport;
