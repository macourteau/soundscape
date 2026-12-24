use serde::{Deserialize, Serialize};
use soundscape_engine::{audio::SAMPLE_RATE, scenes::ControlChange, time::SampleTime};

use crate::message::{LoggedChange, SceneMark};

/// Names the version of the engine. The browser and the command line have the same one when they
/// are built from the same sources of the engine, and then make the same music.
pub const ENGINE_VERSION: &str = env!("ENGINE_VERSION");

/// The recipe of a whole timeline: everything needed to compute it again from its beginning.
///
/// It is kept in files, so other versions must be able to read it. Whoever changes its form raises
/// [`Replay::FORMAT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub struct Replay {
    /// The version of this form.
    pub format: u32,
    /// The [version of the engine](ENGINE_VERSION) that played the timeline.
    pub engine: String,
    /// What times and the length are counted in, for people who read the file.
    pub samples_per_second: u32,
    /// Where the music comes from.
    pub seed: u32,
    /// How much was played.
    pub length: SampleTime,
    /// The scenes that the listener went to. The first one is that of the start.
    pub scenes: Vec<SceneMark>,
    /// The value of every control at the start.
    pub settings: Vec<ControlChange>,
    /// What the listener changed, in order.
    pub changes: Vec<LoggedChange>,
    /// The failure that this recipe leads to, if it was saved because of one. The changes then
    /// include those that were still to come.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
}

/// Why playback stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct Failure {
    /// The last moment that playback is known to have reached. What went wrong may lie as far ahead
    /// of it as the session plans notes.
    pub time: SampleTime,
    /// What the engine said.
    pub reason: String,
}

impl Replay {
    /// The version of the form that this build writes and reads.
    pub const FORMAT: u32 = 1;

    pub(crate) fn new(
        seed: u32,
        length: SampleTime,
        scenes: &[SceneMark],
        settings: Vec<ControlChange>,
        changes: &[LoggedChange],
    ) -> Self {
        Self {
            format: Self::FORMAT,
            engine: ENGINE_VERSION.to_owned(),
            samples_per_second: SAMPLE_RATE,
            seed,
            length,
            scenes: scenes.to_vec(),
            settings,
            changes: changes.to_vec(),
            failure: None,
        }
    }
}
