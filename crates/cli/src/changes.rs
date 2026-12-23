use std::{fs, path::Path};

use anyhow::{Context, Result};
use serde::Deserialize;
use soundscape_engine::scenes::{ControlChange, Controls};

use crate::time::Time;

/// A control change and when it happens.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TimedChange {
    /// From the start of the timeline.
    pub(crate) at: Time,
    pub(crate) set: ControlChange,
}

/// Reads the changes in a file, checks that `controls` can take them and puts them in order.
pub(crate) fn read(path: &Path, controls: Controls) -> Result<Vec<TimedChange>> {
    let text = fs::read_to_string(path);
    let text = text.with_context(|| format!("cannot read {}", path.display()))?;
    parse(&text, controls).with_context(|| format!("{} is not valid", path.display()))
}

fn parse(text: &str, mut controls: Controls) -> Result<Vec<TimedChange>> {
    let mut changes: Vec<TimedChange> = serde_json::from_str(text)?;
    changes.sort_by_key(|change| change.at);
    for change in &changes {
        let checked = controls.apply(change.set);
        checked.with_context(|| format!("the change at {}", change.at))?;
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use soundscape_engine::{scenes::Scene, time::Tempo};

    use super::*;

    fn parse_everyday(text: &str) -> Result<Vec<TimedChange>> {
        parse(text, Scene::Everyday.controls())
    }

    #[test]
    fn changes_are_put_in_order() {
        let text = r#"[
            { "at": "1:00", "set": { "tempo": 72000 } },
            { "at": "30", "set": { "level": { "element": "drone", "range": { "low": 0, "high": 100 } } } },
            { "at": "1:00", "set": { "tempo": 80000 } }
        ]"#;
        let changes = parse_everyday(text).expect("valid changes");
        assert_eq!(changes[0].at, Time(30 * 48_000));
        assert!(matches!(changes[0].set, ControlChange::Level { .. }));
        let tempo = |bpm| ControlChange::Tempo(Tempo::from_bpm(bpm));
        assert_eq!([changes[1].set, changes[2].set], [tempo(72), tempo(80)]);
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
        ] {
            let error = parse_everyday(text).expect_err("invalid changes");
            let error = format!("{error:#}");
            assert!(error.contains(expected), "{error}");
        }
    }
}
