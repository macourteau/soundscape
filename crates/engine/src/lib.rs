//! Generates endless ambient music.
//!
//! Given a seed and control changes, a [`Composition`] writes timed [events](event) with the
//! [`composer`]. It has no clock and makes no system or browser calls, so the same seed and changes
//! always give the same music. The [`instruments`] turn notes into sound. Mixing them is the work of
//! another crate.

pub mod audio;
pub mod chance;
pub mod composer;
mod composition;
mod dsp;
pub mod ear;
pub mod echo;
pub mod element;
pub mod event;
pub mod harmony;
pub mod instruments;
pub mod mixer;
mod music;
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
pub mod usual;

pub use composition::{Composition, WrittenBlock};
pub use music::Music;
pub use playing::Playing;
pub use transport::Transport;
