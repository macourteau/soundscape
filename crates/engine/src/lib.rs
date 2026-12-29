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
pub mod harmony;
pub mod instruments;
pub mod mixer;
mod music;
mod player;
mod playing;
pub mod scenes;
/// Sounds for tests, and measurements of what comes out.
#[cfg(any(test, feature = "test-sound"))]
#[allow(
    dead_code,
    missing_docs,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use,
    reason = "only tests use it, each its own part"
)]
pub mod test_sound;
pub mod time;
mod transport;

pub use composition::{Composition, WrittenBlock};
pub use engine::Engine;
pub use music::Music;
pub use player::Player;
pub use playing::Playing;
pub use transport::Transport;
