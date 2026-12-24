//! What the page and the session tell each other.

use serde::{Deserialize, Serialize};
use soundscape_engine::{
    element::Element,
    event::TimedEvent,
    scenes::{Change, ControlChange, ControlError, Temperature},
    time::SampleTime,
};

/// Something the listener asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Command {
    /// Sets one control. During a replay, the logged changes of that control are dropped.
    SetControl(ControlChange),
    /// Goes to another scene in 25 seconds. During a replay, all later logged changes are dropped.
    ChangeScene {
        /// The name of the scene.
        name: String,
        /// Its controls, if the listener made it. Those that are missing are as in the default
        /// scene. A scene of the engine needs none.
        #[serde(default)]
        controls: Option<Vec<ControlChange>>,
    },
    /// Goes back to the scene before, while [`SceneState::changing`] says so.
    CancelSceneChange,
    /// Keeps the music near how it is at this moment for 15 minutes.
    StayLikeThis,
    /// Goes to a clearly different harmony and other instruments.
    MoveOn,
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
    /// This change took effect. It was not on the recorded timeline yet.
    Change(LoggedChange),
    /// The listener went to a scene here. It was not on the recorded timeline yet.
    SceneMark(SceneMark),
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
    /// The scene has changed, or a scene change has ended.
    Scene(SceneState),
    /// The temperature that is in force. While it moves, this comes a few times per second.
    Temperature(Temperature),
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
    /// The changes the listener made.
    pub changes: Vec<LoggedChange>,
    /// The scenes that the listener went to. The first one is that of the start.
    pub scenes: Vec<SceneMark>,
    /// The levels, once a second.
    pub levels: Vec<Levels>,
}

/// The scene that begins at a moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct SceneMark {
    /// Start of the first block of the scene change.
    pub time: SampleTime,
    /// The name of the scene, if it is known.
    pub name: Option<String>,
}

/// The scene at present.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct SceneState {
    /// The name of the scene, if it is known. The listener may have changed controls since.
    pub name: Option<String>,
    /// Whether playback is still on its way there, so that [`Command::CancelSceneChange`] can go
    /// back.
    pub changing: bool,
}

/// A change the listener made and the moment it takes effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct LoggedChange {
    /// Start of the first block that uses the new value.
    pub time: SampleTime,
    /// The change.
    pub change: Change,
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
    /// The engine has no scene of this name.
    #[error("there is no scene of this name")]
    UnknownScene,
    /// No scene change is under way.
    #[error("no scene change is under way")]
    NoSceneChange,
    /// Nothing has been played yet.
    #[error("the music has not begun")]
    NotBegun,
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
