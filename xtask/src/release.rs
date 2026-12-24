//! Decides whether the command-line program is due for a release, and as which version.
//!
//! A release is a tag on `main`, `v` and the version. Between tags, the version is worked out from
//! the commits, and nothing is written back to the repository.

use std::{
    collections::BTreeSet,
    fmt::{self, Display, Formatter, Write},
    path::Path,
    process::Command,
    str::FromStr,
};

use anyhow::{Context, Error, Result, bail, ensure};

use crate::{
    PROGRAM,
    packages::{Shipped, output, shipped, title},
};

/// The version of the workspace. A release never has a lower one, so the first release takes it, and
/// raising it is how to get to 1.0.0.
const LOWEST: &str = env!("CARGO_PKG_VERSION");

/// Ends the subject of a commit in the output of git, and ends its body.
const FIELD: char = '\x1f';
const RECORD: char = '\x1e';

/// A release to make.
pub(crate) struct Release {
    pub(crate) version: Version,
    /// What changed, in Markdown.
    pub(crate) notes: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version {
    major: u64,
    minor: u64,
    patch: u64,
}

/// How much a change matters to who uses the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Change {
    Other,
    Feature,
    Breaking,
}

/// The release to make of the current commit, if anything in the program has changed since the
/// last one. With `always`, there is one even if nothing has.
pub(crate) fn due(root: &Path, always: bool) -> Result<Option<Release>> {
    let lowest = LOWEST.parse()?;
    let Some(last) = last_version(root)? else {
        return Ok(Some(Release {
            version: lowest,
            notes: "The first release.\n".to_owned(),
        }));
    };
    let last_tag = format!("v{last}");
    let program = shipped(root, PROGRAM, "all")?;

    // Every file counts, whatever its commit says: the version of the engine, which replay files
    // name, is computed from all of its sources. The first two have the settings of the compiler.
    let mut paths = vec!["Cargo.toml".to_owned(), ".cargo/config.toml".to_owned()];
    for folder in &program.own {
        let folder = folder.strip_prefix(root)?.display();
        paths.push(folder.to_string());
        paths.push(format!(":(exclude){folder}/tests"));
    }
    let on_paths = |arguments: &[&str]| {
        let paths = paths.iter().map(String::as_str);
        let arguments = arguments.iter().copied().chain(["--"]).chain(paths);
        git(root, &arguments.collect::<Vec<_>>())
    };
    let is_changed = !on_paths(&["diff", "--name-only", &last_tag, "HEAD"])?.is_empty();
    let libraries = new_libraries(root, &last_tag, &program)?;
    if !always && !is_changed && libraries.is_empty() {
        return Ok(None);
    }

    let format = format!("--format=%s{FIELD}%b{RECORD}");
    let range = format!("{last_tag}..HEAD");
    let log = on_paths(&["log", "--no-merges", &format, &range])?;
    let commits = log
        .split(RECORD)
        .filter_map(|commit| commit.split_once(FIELD));
    let mut change = Change::Other;
    let mut notes = String::new();
    for (subject, body) in commits {
        let subject = subject.trim();
        change = change.max(Change::of(subject, body));
        writeln!(notes, "- {subject}")?;
    }
    if !libraries.is_empty() {
        writeln!(notes, "- Updated libraries: {}", libraries.join(", "))?;
    }
    Ok(Some(Release {
        version: last.after(change).max(lowest),
        notes,
    }))
}

/// The version of the last release that the current commit comes after.
fn last_version(root: &Path) -> Result<Option<Version>> {
    let tags = git(root, &["tag", "--merged", "HEAD", "--list", "v*"])?;
    let versions = tags.lines().filter_map(|tag| tag[1..].parse().ok());
    Ok(versions.max())
}

/// The libraries in the program that it did not have in that version when `tag` was made.
fn new_libraries(root: &Path, tag: &str, program: &Shipped) -> Result<Vec<String>> {
    let checkout = root.join("target/last-release");
    let path = checkout.to_str().context("the path is not a text")?;
    if checkout.exists() {
        git(root, &["worktree", "remove", "--force", path])?;
    }
    git(root, &["worktree", "add", "--detach", path, tag])?;
    let before = shipped(&checkout, PROGRAM, "all")?;
    git(root, &["worktree", "remove", "--force", path])?;

    let titles = |program: &Shipped| program.libraries.iter().map(title).collect::<Result<_>>();
    let (before, after): (BTreeSet<_>, BTreeSet<_>) = (titles(&before)?, titles(program)?);
    Ok(after.difference(&before).cloned().collect())
}

fn git(root: &Path, arguments: &[&str]) -> Result<String> {
    output(Command::new("git").current_dir(root).args(arguments))
}

impl Change {
    fn of(subject: &str, body: &str) -> Self {
        let prefix = subject.split_once(':').map_or("", |(prefix, _)| prefix);
        if prefix.ends_with('!')
            || body
                .lines()
                .any(|line| line.starts_with("BREAKING CHANGE:"))
        {
            Self::Breaking
        } else if prefix.split('(').next() == Some("feat") {
            Self::Feature
        } else {
            Self::Other
        }
    }
}

impl Version {
    fn after(self, change: Change) -> Self {
        let Self {
            major,
            minor,
            patch,
        } = self;
        let (major, minor, patch) = match change {
            Change::Breaking if major > 0 => (major + 1, 0, 0),
            Change::Breaking | Change::Feature => (major, minor + 1, 0),
            Change::Other => (major, minor, patch + 1),
        };
        Self {
            major,
            minor,
            patch,
        }
    }
}

impl FromStr for Version {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let numbers = text
            .split('.')
            .map(str::parse)
            .collect::<Result<Vec<_>, _>>();
        let numbers = numbers.with_context(|| format!("{text} is not a version"))?;
        let [major, minor, patch] = numbers[..] else {
            bail!("{text} is not a version");
        };
        let version = Self {
            major,
            minor,
            patch,
        };
        // `01.2.3` and `+1.2.3` are numbers too, but the tag is looked up by the version.
        ensure!(version.to_string() == text, "{text} is not a version");
        Ok(version)
    }
}

impl Display for Version {
    fn fmt(&self, formatter: &mut Formatter) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(version: &str, commits: &[(&str, &str)]) -> String {
        let changes = commits
            .iter()
            .map(|(subject, body)| Change::of(subject, body));
        let version: Version = version.parse().expect("a version");
        version.after(changes.max().expect("a commit")).to_string()
    }

    #[test]
    fn the_change_that_matters_most_decides_the_version() {
        let fix = ("fix: feature: a: b", "");
        let feature = ("feat(cli): a", "No BREAKING CHANGE: here");
        assert_eq!(after("0.1.9", &[fix]), "0.1.10");
        assert_eq!(after("0.1.9", &[("Merge feat: a", ""), fix]), "0.1.10");
        assert_eq!(after("0.1.9", &[fix, feature, fix]), "0.2.0");
        assert_eq!(after("1.1.9", &[feature]), "1.2.0");
        for breaking in [("refactor!: a", ""), ("fix: a", "b\n\nBREAKING CHANGE: c")] {
            // Before 1.0.0, a breaking change raises the second number.
            assert_eq!(after("0.1.9", &[feature, breaking]), "0.2.0");
            assert_eq!(after("1.1.9", &[feature, breaking]), "2.0.0");
        }
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let versions = ["0.9.0", "0.10.0", "0.2.11"].map(|text| text.parse::<Version>().ok());
        assert_eq!(versions.into_iter().max(), Some("0.10.0".parse().ok()));
        for other in ["1.0", "1.0.0-rc1", "iew", "01.2.3", "+1.2.3"] {
            assert!(other.parse::<Version>().is_err(), "{other}");
        }
    }
}
