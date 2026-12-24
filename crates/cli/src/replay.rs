use std::{fmt::Display, fs, path::Path};

use anyhow::{Context, Result, anyhow, ensure};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use soundscape_engine::{
    audio::SAMPLE_RATE,
    scenes::{Controls, Scene, Steering},
    time::SampleTime,
};
use soundscape_session::{ENGINE_VERSION, Failure, LoggedChange, Replay};

use crate::time::Time;

/// A timeline that was saved as a recipe.
pub(crate) struct Recipe {
    pub(crate) seed: u32,
    pub(crate) controls: Controls,
    /// In the order they happen.
    pub(crate) changes: Vec<LoggedChange>,
    /// Up to where it can be rendered.
    pub(crate) length: SampleTime,
}

/// How far a recipe goes on after a failure. The session looks 15 seconds ahead, so the cause can be
/// that much later than the moment at which playback stopped.
const AFTER_FAILURE: u64 = 20 * SAMPLE_RATE as u64;

/// What every form of the file has.
#[derive(Deserialize)]
struct Version {
    format: u32,
    engine: String,
}

/// The parts of a [`Replay`] that the music depends on. Another version of the engine may have
/// other controls, so these are read one by one.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Contents {
    samples_per_second: u32,
    seed: u32,
    length: SampleTime,
    settings: Vec<Value>,
    changes: Vec<Value>,
    failure: Option<Failure>,
}

/// Reads a replay file. Says so if the music may come out differently, and if playback failed.
pub(crate) fn read(path: &Path) -> Result<Recipe> {
    let text = fs::read_to_string(path);
    let text = text.with_context(|| format!("cannot read {}", path.display()))?;
    let (recipe, warnings) =
        parse(&text).with_context(|| format!("{} is not a valid replay file", path.display()))?;
    for warning in warnings {
        eprintln!("{warning}");
    }
    Ok(recipe)
}

fn parse(text: &str) -> Result<(Recipe, Vec<String>)> {
    let Version { format, engine } = serde_json::from_str(text)?;
    ensure!(
        format == Replay::FORMAT,
        "it has format {format}, and this command reads format {}",
        Replay::FORMAT
    );
    let contents: Contents = serde_json::from_str(text)?;
    ensure!(
        contents.samples_per_second == SAMPLE_RATE,
        "it counts {} samples per second instead of {SAMPLE_RATE}",
        contents.samples_per_second
    );
    let is_empty = contents.length.0 == 0 && contents.failure.is_none();
    ensure!(!is_empty, "nothing was played yet");

    let mut reader = Reader::new(&engine);
    let mut controls = Scene::Everyday.controls();
    for setting in contents.settings {
        reader.take("setting", setting, |&setting| controls.apply(setting))?;
    }
    let mut steering = Steering::new(controls);
    let mut changes = Vec::new();
    for change in contents.changes {
        let check = |logged: &LoggedChange| steering.apply(logged.change, logged.time);
        changes.extend(reader.take("change", change, check)?);
    }
    changes.sort_by_key(|logged| logged.time);
    let mut length = contents.length;
    if let Some(Failure { time, reason }) = contents.failure {
        reader
            .warnings
            .push(format!("Playback failed after {}: {reason}", Time(time.0)));
        length = length.max(time + AFTER_FAILURE);
    }
    let recipe = Recipe {
        seed: contents.seed,
        controls,
        changes,
        length,
    };
    Ok((recipe, reader.warnings))
}

/// Reads what may come from another version of the engine.
struct Reader {
    is_same_engine: bool,
    warnings: Vec<String>,
}

impl Reader {
    fn new(engine: &str) -> Self {
        let is_same_engine = engine == ENGINE_VERSION;
        let warning = format!(
            "The replay file comes from another version of the engine ({engine}, this is \
             {ENGINE_VERSION}). The music may differ"
        );
        Self {
            is_same_engine,
            warnings: (!is_same_engine).then_some(warning).into_iter().collect(),
        }
    }

    /// Reads and checks one item. If this version of the engine does not know what another one
    /// wrote, it is left out.
    fn take<T: DeserializeOwned, E: Display>(
        &mut self,
        what: &str,
        item: Value,
        check: impl FnOnce(&T) -> Result<(), E>,
    ) -> Result<Option<T>> {
        let shown = item.to_string();
        let read = serde_json::from_value(item).map_err(|error| error.to_string());
        let checked = read.and_then(|item| match check(&item) {
            Ok(()) => Ok(item),
            Err(error) => Err(error.to_string()),
        });
        match checked {
            Ok(item) => Ok(Some(item)),
            Err(reason) if self.is_same_engine => Err(anyhow!("the {what} {shown}: {reason}")),
            Err(reason) => {
                self.warnings
                    .push(format!("The {what} {shown} is left out: {reason}"));
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use soundscape_engine::time::Tempo;
    use soundscape_session::{Command, Session};

    use super::*;

    /// A recipe as the page saves it, after a change and a second of music.
    fn saved() -> Value {
        let mut session = Session::new(3, Scene::Everyday.controls(), None, false);
        let change = json!({ "setControl": { "tempo": 72_000 } });
        let change: Command = serde_json::from_value(change).expect("a command");
        session.execute(change).expect("a valid change");
        while session.time().0 < u64::from(SAMPLE_RATE) {
            session.render();
        }
        serde_json::to_value(session.replay()).expect("a recipe")
    }

    #[test]
    fn recipe_of_this_engine_is_read_without_a_word() {
        let (recipe, warnings) = parse(&saved().to_string()).expect("a valid file");
        assert_eq!(warnings, [""; 0]);
        assert_eq!((recipe.seed, recipe.length), (3, SampleTime(48_000)));
        assert_eq!(recipe.controls, Scene::Everyday.controls());
        assert_eq!(recipe.changes.len(), 1);
    }

    #[test]
    fn recipe_of_another_engine_is_read_as_far_as_it_is_known() {
        let mut file = saved();
        file["engine"] = "older".into();
        let tempo = json!({ "tempo": 90_000 });
        file["settings"] = json!([{ "warmth": 300 }, tempo]);
        let changes = file["changes"].as_array_mut().expect("a list");
        changes.push(json!({ "time": 256, "change": { "set": { "warmth": 500 } } }));
        changes.push(json!({ "time": 0, "change": { "set": { "tempo": 7 } } }));
        let (recipe, warnings) = parse(&file.to_string()).expect("a readable file");
        assert_eq!(recipe.controls.tempo, Tempo::from_bpm(90));
        assert_eq!(recipe.changes.len(), 1);
        assert_eq!(warnings.len(), 4);
        assert!(warnings[0].contains("another version of the engine (older, this is "));
        let left_out = r#"The setting {"warmth":300} is left out: unknown variant `warmth`"#;
        assert!(warnings[1].starts_with(left_out), "{}", warnings[1]);
    }

    #[test]
    fn mistakes_are_explained() {
        for (field, value, expected) in [
            (
                "format",
                json!(2),
                "it has format 2, and this command reads",
            ),
            (
                "samplesPerSecond",
                json!(44_100),
                "44100 samples per second",
            ),
            ("length", json!(0), "nothing was played yet"),
            ("seed", Value::Null, "invalid type: null"),
            (
                "changes",
                json!([{ "time": 0 }]),
                r#"the change {"time":0}: missing field"#,
            ),
            (
                "settings",
                json!([{ "instruments": { "element": "drone", "allowed": [] } }]),
                "an element needs",
            ),
        ] {
            let mut file = saved();
            file[field] = value;
            let error = parse(&file.to_string()).err().expect("an invalid file");
            let error = format!("{error:#}");
            assert!(error.contains(expected), "{error}");
        }
    }
}
