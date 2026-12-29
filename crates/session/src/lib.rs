//! Plays the music and carries out the listener's commands.
//!
//! The page drives a [`Session`]: [`Command`]s go in, and blocks of audio and [`Update`]s come out.
//! The session knows no clock, no storage and no threads. Its host asks for audio when playback
//! needs it, gives it time for background work, and keeps its history for the next visit.
//!
//! Played time forms *branches*. Each has a log of control changes, and snapshots of the music from
//! which any moment can be played again. A seek plays the music silently from a snapshot to its
//! target, beside what is heard, and then fades to it. Its notes are the same as before. Its sound
//! may differ a little, because it began in silence.

mod approach;
mod branch;
mod fade;
mod history;
mod message;
mod plan;
mod playback;
mod replay;
mod session;
mod settings;

pub use approach::{Approach, Arrival};
pub use branch::{follow, play};
pub use history::{OpenError, Save};
pub use message::{
    Command, CommandError, Levels, LoggedChange, Offer, Reach, SceneMark, SceneState, SeekChoice,
    SeekProgress, Timeline, Update,
};
pub use replay::{ENGINE_VERSION, Failure, Replay};
pub use session::{Session, Work};
