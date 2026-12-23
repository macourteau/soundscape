//! What the page and the session tell each other.

use serde::{Deserialize, Serialize};
use soundscape_engine::{
    element::Element,
    event::TimedEvent,
    scenes::{ControlChange, ControlError},
    time::SampleTime,
};

/// Something the listener asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Command {
    /// Sets one control. During a replay, the logged changes of that control are dropped.
    SetControl(ControlChange),
    /// Tells the session whether playback is paused. A seek then moves without a fade.
    SetPaused(bool),
    /// Moves playback to another moment of the timeline, or to the closest one that can be
    /// reached. It replaces a seek that is still under way.
    Seek {
        /// The moment.
        to: SampleTime,
        /// Whether the tab is hidden. There is nobody to ask then, so changes are replayed.
        hidden: bool,
    },
    /// Answers the question that a seek asked. After a seek in a hidden tab, chooses differently.
    Choose(SeekChoice),
    /// Gives up a seek that has not moved playback yet.
    CancelSeek,
    /// Goes back to where the last seek started.
    Return,
}

/// What happens to control changes that were made after the moment a seek goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum SeekChoice {
    /// They happen again at the same moments.
    ReplayChanges,
    /// The controls stay as they are at the time of the seek.
    KeepCurrent,
    /// The controls go back to what they were at that moment, and stay there.
    RestoreEarlier,
}

/// Something the page should know about. It is heard about 200 ms later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify), tsify(missing_as_null))]
#[serde(rename_all = "camelCase")]
pub enum Update {
    /// The timeline up to where it is recorded. It replaces all that the page knew.
    Timeline(Timeline),
    /// Playback has left the recorded timeline here. What was recorded or planned later is gone.
    Cut(SampleTime),
    /// This happened. It was not on the recorded timeline yet.
    Event(TimedEvent),
    /// This control change took effect. It was not on the recorded timeline yet.
    Change(LoggedChange),
    /// The levels at this moment. They were not on the recorded timeline yet.
    Levels(Levels),
    /// What is going to happen. It replaces all that was planned from `from` on.
    Planned {
        /// Start of the planned stretch.
        from: SampleTime,
        /// Its events.
        events: Vec<TimedEvent>,
    },
    /// These controls have these values from now on.
    Controls(Vec<ControlChange>),
    /// Playback continues at another moment.
    Moved {
        /// Frames of audio that were rendered before it.
        frame: u64,
        /// The moment.
        time: SampleTime,
        /// Whether audio that was rendered but not heard yet is dropped, because playback is
        /// paused.
        dropped: bool,
    },
    /// The seek under way, or none.
    Seek(Option<SeekProgress>),
    /// What the listener can do about the last seek, or nothing.
    Offer(Option<Offer>),
    /// How far back a seek can go.
    Reach(Reach),
    /// A seek could not be carried out. Playback goes on as before.
    SeekFailed,
}

/// The recorded part of a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct Timeline {
    /// Where the recorded part ends.
    pub end: SampleTime,
    /// What happened. It begins with what was still in force at the start.
    pub events: Vec<TimedEvent>,
    /// The control changes.
    pub changes: Vec<LoggedChange>,
    /// The levels, once a second.
    pub levels: Vec<Levels>,
}

/// A control change and the moment it takes effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct LoggedChange {
    /// Start of the first block that uses the new value.
    pub time: SampleTime,
    /// The new value.
    pub change: ControlChange,
}

/// Where the level of every element is within its range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct Levels {
    /// The moment.
    pub time: SampleTime,
    /// The levels in thousandths, in the order of [`Element::ALL`].
    pub levels: [u16; Element::ALL.len()],
}

/// A seek that has not moved playback yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct SeekProgress {
    /// The moment it goes to.
    pub target: SampleTime,
    /// Whether it waits for the listener's choice.
    pub asking: bool,
    /// How much of the preparation is done, in percent.
    pub percent: u8,
}

/// What the listener can do until playback catches up with the point where the last seek started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct Offer {
    /// The moment to which [`Command::Return`] goes.
    pub origin: SampleTime,
    /// Whether changes are being replayed without a question, so that [`Command::Choose`] can
    /// still choose differently.
    pub choices: bool,
}

/// How far back a seek can go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct Reach {
    /// The earliest moment.
    pub earliest: SampleTime,
    /// Whether the timeline is being saved. Without that, a seek reaches back 5 minutes.
    pub saved: bool,
}

/// Why a command was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    /// The new value of a control is invalid.
    #[error(transparent)]
    Control(#[from] ControlError),
    /// No seek is waiting for a choice, and none can be chosen differently.
    #[error("there is no choice to make")]
    NoChoice,
    /// No seek is under way.
    #[error("no seek is under way")]
    NoSeek,
    /// Playback has caught up with where the last seek started, or there was no seek.
    #[error("there is nowhere to return to")]
    NoReturn,
}
