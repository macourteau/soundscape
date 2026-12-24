use std::{fs, path::Path};

use anyhow::{Context, Result};
use serde::Deserialize;
use soundscape_engine::{
    audio::BLOCK,
    scenes::{ControlChange, Scene},
    time::SampleTime,
};
use soundscape_session::{Command, LoggedChange, Session};

use crate::time::Time;

/// Something the listener does, and when.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "Entry")]
struct Step {
    /// From the start of the timeline.
    at: Time,
    command: Command,
}

/// The form of a step in the file. It has a time and one other field.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    at: Time,
    set: Option<ControlChange>,
    scene: Option<String>,
    press: Option<Button>,
}

/// A button of the page.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Button {
    CancelSceneChange,
    StayLikeThis,
    MoveOn,
}

impl TryFrom<Entry> for Step {
    type Error = String;

    fn try_from(entry: Entry) -> Result<Self, String> {
        let command = match (entry.set, entry.scene, entry.press) {
            (Some(change), None, None) => Command::SetControl(change),
            (None, Some(name), None) => Command::ChangeScene {
                name: crate::scene(&name)?.name().to_owned(),
                controls: None,
            },
            (None, None, Some(button)) => match button {
                Button::CancelSceneChange => Command::CancelSceneChange,
                Button::StayLikeThis => Command::StayLikeThis,
                Button::MoveOn => Command::MoveOn,
            },
            _ => return Err("a change has one of `set`, `scene` and `press`".to_owned()),
        };
        let at = entry.at;
        Ok(Self { at, command })
    }
}

/// Reads the changes in a file and works out what they do to the music from this seed and scene
/// before `end`.
pub(crate) fn read(path: &Path, seed: u32, scene: Scene, end: Time) -> Result<Vec<LoggedChange>> {
    let text = fs::read_to_string(path);
    let text = text.with_context(|| format!("cannot read {}", path.display()))?;
    let steps = parse(&text);
    let mut steps = steps.with_context(|| format!("{} is not valid", path.display()))?;
    let late = steps.partition_point(|step| step.at < end);
    for step in steps.drain(late..) {
        let at = step.at;
        eprintln!("The change at {at} has no effect: the stretch ends at {end}");
    }
    log(&steps, seed, scene)
}

/// Returns the steps in order.
fn parse(text: &str) -> Result<Vec<Step>> {
    let mut steps: Vec<Step> = serde_json::from_str(text)?;
    steps.sort_by_key(|step| step.at);
    let mut controls = Scene::Everyday.controls();
    for step in &steps {
        if let Command::SetControl(change) = step.command {
            let checked = controls.apply(change);
            checked.with_context(|| step.name())?;
        }
    }
    Ok(steps)
}

/// What the engine has to be told, and when.
///
/// What a scene or a button does depends on the music at that moment, so a session plays up to the
/// last of them.
fn log(steps: &[Step], seed: u32, scene: Scene) -> Result<Vec<LoggedChange>> {
    let is_set = |step: &Step| matches!(step.command, Command::SetControl(_));
    let played = steps.iter().rposition(|step| !is_set(step));
    let played = played.map_or(0, |last| last + 1);
    let mut changes = Vec::new();
    if let Some(last) = steps[..played].last() {
        eprintln!("Playing up to {} to see what the changes do", last.at);
        let mut session = Session::new(seed, scene.controls(), None, false);
        for step in &steps[..played] {
            while session.time() < step.start() {
                session.render();
            }
            let done = session.execute(step.command.clone());
            done.with_context(|| step.name())?;
        }
        session.render();
        changes = session.replay().changes;
    }
    changes.extend(
        steps[played..]
            .iter()
            .filter_map(|step| match step.command {
                Command::SetControl(change) => Some(LoggedChange {
                    time: step.start(),
                    change: change.into(),
                }),
                _ => None,
            }),
    );
    Ok(changes)
}

impl Step {
    /// A change takes effect with the first block that starts at its time or later.
    fn start(&self) -> SampleTime {
        SampleTime(self.at.0.next_multiple_of(BLOCK as u64))
    }

    fn name(&self) -> String {
        format!("the change at {}", self.at)
    }
}

#[cfg(test)]
mod tests {
    use soundscape_engine::{
        scenes::{Change, Course},
        time::Tempo,
    };

    use super::*;

    #[test]
    fn changes_are_put_in_order() {
        let text = r#"[
            { "at": "1:00", "set": { "tempo": 72000 } },
            { "at": "30", "set": { "level": { "element": "drone", "range": { "low": 0, "high": 100 } } } },
            { "at": "1:00", "set": { "tempo": 80000 } }
        ]"#;
        let steps = parse(text).expect("valid changes");
        let changes = log(&steps, 1, Scene::Everyday).expect("changes that make sense");
        assert_eq!(changes[0].time, SampleTime(30 * 48_000));
        assert!(matches!(
            changes[0].change,
            Change::Set(ControlChange::Level { .. })
        ));
        let tempo = |bpm| Change::Set(ControlChange::Tempo(Tempo::from_bpm(bpm)));
        assert_eq!(
            [changes[1].change, changes[2].change],
            [tempo(72), tempo(80)]
        );
    }

    #[test]
    fn errors_say_what_is_wrong_and_where() {
        for (text, expected) in [
            (
                r#"[{ "at": "soon", "set": { "tempo": 72000 } }]"#,
                "1:02:03",
            ),
            (r#"[{ "at": "1", "set": { "tempo": 7 } }]"#, "from 30000"),
            (r#"[{ "at": "1", "set": { "speed": 7 } }]"#, "`tempo`"),
            ("[\n{ \"set\": { \"tempo\": 72000 } }]", "`at` at line 2"),
            (
                r#"[{ "at": "61", "set": { "instruments": { "element": "drone", "allowed": [] } } }]"#,
                "the change at 1:01: an element needs",
            ),
            (r#"[{ "at": "1" }]"#, "one of `set`, `scene` and `press`"),
            (
                r#"[{ "at": "1", "press": "moveOn", "set": { "tempo": 72000 } }]"#,
                "one of `set`, `scene` and `press`",
            ),
            (r#"[{ "at": "1", "scene": "nowhere" }]"#, "the scenes are"),
            (r#"[{ "at": "1", "press": "stop" }]"#, "`stayLikeThis`"),
            (
                r#"[{ "at": "0", "press": "stayLikeThis" }]"#,
                "the change at 0:00: the music has not begun",
            ),
            (
                r#"[{ "at": "0:01", "press": "cancelSceneChange" }]"#,
                "the change at 0:01: no scene change is under way",
            ),
        ] {
            let changes = parse(text).and_then(|steps| log(&steps, 1, Scene::Everyday));
            let error = changes.expect_err("invalid changes");
            let error = format!("{error:#}");
            assert!(error.contains(expected), "{error}");
        }
    }
    #[test]
    fn scenes_and_buttons_become_what_the_page_would_log() {
        let text = r#"[
            { "at": "0:01", "set": { "tempo": 90000 } },
            { "at": "0:02", "scene": "everyday" },
            { "at": "0:03", "press": "cancelSceneChange" },
            { "at": "0:04", "press": "stayLikeThis" },
            { "at": "0:05", "press": "moveOn" },
            { "at": "0:06", "set": { "tempo": 72000 } }
        ]"#;
        let steps = parse(text).expect("valid changes");
        let changes = log(&steps, 1, Scene::Everyday).expect("changes that make sense");
        assert!(
            changes
                .iter()
                .map(|logged| logged.time.0)
                .eq((1..=6).map(|s| s * 48_000))
        );
        let tempo = |bpm| ControlChange::Tempo(Tempo::from_bpm(bpm));
        let [first, there, back, stay, move_on, last] =
            [0, 1, 2, 3, 4, 5].map(|i| changes[i].change);
        assert_eq!(
            [first, last],
            [Change::Set(tempo(90)), Change::Set(tempo(72))]
        );
        assert_eq!(
            [there, back],
            [Change::Glide(tempo(60)), Change::Glide(tempo(90))]
        );
        let time = |second: u64| SampleTime(second * 48_000);
        assert!(matches!(stay, Change::Course(Course::Stay(m)) if m.time == time(4)));
        assert!(matches!(move_on, Change::Course(Course::MoveOn(m)) if m.time == time(5)));
    }
}
