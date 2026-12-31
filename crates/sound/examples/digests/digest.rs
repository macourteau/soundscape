//! Digests of music, and how two lists of them differ.

use std::{
    collections::HashSet,
    fmt::{self, Display, Formatter},
    hash::{DefaultHasher, Hasher},
};

use soundscape_engine::{audio::StereoBlock, event::TimedEvent};

/// What a part has if nothing happened in it.
const NOTHING: &str = "nothing";

/// Two parts have the same digest if they hold the same.
///
/// The hasher may be another one in another version of Rust. So may the last digits of a sine, so
/// digests of two compilers cannot be compared in any case.
#[derive(Debug, Clone, Default)]
pub(crate) struct Digest {
    hasher: DefaultHasher,
    is_something: bool,
}

impl Digest {
    pub(crate) fn add_events(&mut self, events: &[TimedEvent]) {
        for event in events {
            let bytes = postcard::to_allocvec(event).expect("an event can always be written");
            self.hasher.write(&bytes);
            self.is_something = true;
        }
    }

    pub(crate) fn add_sound(&mut self, sound: &StereoBlock) {
        for (&left, &right) in sound.left.iter().zip(&sound.right) {
            // Zero has a sign that nobody hears. Adding zero takes it away.
            let [left, right] = [left, right].map(|sample| sample + 0.0);
            self.is_something |= left != 0.0 || right != 0.0;
            let both = u64::from(left.to_bits()) << 32 | u64::from(right.to_bits());
            self.hasher.write_u64(both);
        }
    }
}

impl Display for Digest {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.is_something {
            write!(f, "{:016x}", self.hasher.finish())
        } else {
            f.write_str(NOTHING)
        }
    }
}

/// A line of the list: the digest of one part in one minute of a piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Line<'a> {
    scene: &'a str,
    rate: &'a str,
    minute: u32,
    part: &'a str,
    digest: &'a str,
}

impl<'a> Line<'a> {
    fn read(line: &'a str) -> Result<Self, String> {
        let fields: Vec<_> = line.split(' ').collect();
        let [scene, rate, minute, part, digest] = fields[..] else {
            return Err(format!("this is no digest: {line}"));
        };
        let minute = minute.parse().map_err(|_| format!("no minute: {line}"))?;
        Ok(Self {
            scene,
            rate,
            minute,
            part,
            digest,
        })
    }

    /// The minute of a piece.
    const fn moment(&self) -> (&str, &str, u32) {
        (self.scene, self.rate, self.minute)
    }

    /// What the digest is of.
    const fn place(&self) -> ((&str, &str, u32), &str) {
        (self.moment(), self.part)
    }
}

/// How one part differs over all pieces.
struct Part<'a> {
    name: &'a str,
    minutes: usize,
    /// Those that differ, by minute and then in the order of the list.
    different: Vec<Line<'a>>,
    /// Whether either build ever has something in it.
    is_something: bool,
}

/// What is different between two lists.
pub(crate) struct Comparison<'a> {
    /// In the order of the list.
    parts: Vec<Part<'a>>,
}

impl<'a> Comparison<'a> {
    /// Fails if the lists are not about the same pieces.
    pub(crate) fn new(before: &'a str, after: &'a str) -> Result<Self, String> {
        let read = |list: &'a str| list.lines().map(Line::read).collect::<Result<Vec<_>, _>>();
        let [before, after] = [read(before)?, read(after)?];
        if before.is_empty()
            || !before
                .iter()
                .map(Line::place)
                .eq(after.iter().map(Line::place))
        {
            return Err("the two files are not about the same pieces and parts".to_owned());
        }
        let mut seen = HashSet::new();
        let names = before.iter().map(|line| line.part);
        let names: Vec<_> = names.filter(|&name| seen.insert(name)).collect();
        let parts = names.into_iter().map(|name| {
            let lines = before.iter().zip(&after);
            let lines: Vec<_> = lines.filter(|(line, _)| line.part == name).collect();
            let different = lines.iter().filter(|(before, after)| before != after);
            let mut different: Vec<_> = different.map(|(line, _)| **line).collect();
            different.sort_by_key(|line| line.minute);
            Part {
                name,
                minutes: lines.len(),
                different,
                is_something: lines
                    .iter()
                    .any(|(before, after)| [before.digest, after.digest] != [NOTHING; 2]),
            }
        });
        Ok(Self {
            parts: parts.collect(),
        })
    }

    pub(crate) fn is_same(&self) -> bool {
        self.parts.iter().all(|part| part.different.is_empty())
    }
}

impl Display for Comparison<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (events, sounds): (Vec<_>, Vec<_>) =
            self.parts.iter().partition(|part| part.name == "Events");
        for (what, parts) in [("Events", events), ("Sound", sounds)] {
            let is_same = parts.iter().all(|part| part.different.is_empty());
            writeln!(
                f,
                "{what}: {}",
                if is_same { "the same" } else { "different" }
            )?;
        }
        let silent = self.parts.iter().filter(|part| !part.is_something);
        for part in silent {
            writeln!(f, "Nothing is proved about {}: it is silent", part.name)?;
        }
        if self.is_same() {
            return Ok(());
        }
        let firsts = self.parts.iter().filter_map(|part| part.different.first());
        if let Some(first) = firsts.min_by_key(|line| line.minute) {
            let is_then = |line: &Line<'_>| line.moment() == first.moment();
            let has_it = |part: &&Part<'_>| part.different.iter().any(is_then);
            let parts = self.parts.iter().filter(has_it).map(|part| part.name);
            let (minute, scene, rate) = (first.minute, first.scene, first.rate);
            writeln!(
                f,
                "\nDiffers first: {minute}:00 to {}:00 of {scene} at {rate} Hz, in {}",
                minute + 1,
                parts.collect::<Vec<_>>().join(", ")
            )?;
        }
        writeln!(f, "\nPart          differs   first")?;
        for part in &self.parts {
            let Some(first) = part.different.first() else {
                continue;
            };
            writeln!(
                f,
                "{:<13} {:>3}/{}   from {}:00, {} at {} Hz",
                part.name,
                part.different.len(),
                part.minutes,
                first.minute,
                first.scene,
                first.rate
            )?;
        }
        Ok(())
    }
}
