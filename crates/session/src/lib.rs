//! Plays the engine and carries out the listener's commands.
//!
//! The page drives a [`Session`]: [`Command`]s go in, and blocks of audio and [`Update`]s come out.
//! The session knows no clock, no storage and no threads. Its host asks for audio when playback
//! needs it, gives it time for background work, and reads and writes snapshots for it.
//!
//! Played time forms *branches*. Each has a log of control changes, and snapshots of the engine
//! from which any moment can be played again. A seek plays a second engine silently from a snapshot
//! to its target, and then fades to it.

mod approach;
mod branch;
mod fade;
mod history;
mod message;
mod plan;
mod replay;
mod session;
mod settings;

pub use approach::{Approach, Step};
pub use branch::{SnapshotId, play};
pub use history::Save;
pub use message::{
    Command, CommandError, Levels, LoggedChange, Offer, Reach, SceneMark, SceneState, SeekChoice,
    SeekProgress, Timeline, Update,
};
pub use replay::{ENGINE_VERSION, Failure, Replay};
pub use session::{OpenError, Session, Work};
