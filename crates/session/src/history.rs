use std::iter;

use serde::{Deserialize, Serialize};
use soundscape_engine::{
    Snapshot, SnapshotError,
    audio::SAMPLE_RATE,
    scenes::{ControlChange, Controls},
    time::SampleTime,
};

use crate::{
    approach::LONGEST_LEAD,
    branch::{Branch, Kept},
    message::SceneMark,
    settings::{Action, Settings},
};

const MINUTE: u64 = 60 * SAMPLE_RATE as u64;

/// Time between two snapshots.
pub(crate) const SNAPSHOT_EVERY: u64 = 10 * SAMPLE_RATE as u64;

/// Time between two saves. A whole number of snapshots, so that there is one of the moment that is
/// saved.
pub(crate) const SAVE_EVERY: u64 = MINUTE;

/// How long before the end of a branch its snapshots are kept: for the hour that the page promises,
/// and for what is played silently before the first moment of it. That begins at a snapshot, so
/// there is one interval more.
const KEPT_FOR: u64 = 60 * MINUTE + LONGEST_LEAD + SNAPSHOT_EVERY;

/// Everything about the past: the current branch and the one before it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct History {
    pub(crate) beginning: Beginning,
    pub(crate) current: Branch,
    /// None once playback has caught up with it.
    pub(crate) origin: Option<Origin>,
}

/// What every branch began with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Beginning {
    pub(crate) seed: u32,
    pub(crate) controls: Controls,
}

/// A saved timeline could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    /// The history is damaged.
    #[error("the saved history is damaged: {0}")]
    History(#[from] postcard::Error),
    /// The music at one of its moments is damaged.
    #[error(transparent)]
    Snapshot(#[from] SnapshotError),
}

/// Where the last seek started.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Origin {
    pub(crate) time: SampleTime,
    /// The settings at that moment.
    pub(crate) settings: Settings,
    /// The branch it is on, if playback has left that branch.
    pub(crate) branch: Option<Branch>,
    /// Set while the listener can still choose differently.
    pub(crate) late: Option<Late>,
}

/// A replay that nobody was asked about.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Late {
    /// The settings at the moment the seek went to.
    pub(crate) earlier: Settings,
    /// What the listener has done since.
    pub(crate) touched: Vec<Action>,
}

/// One of the branches in the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Current,
    /// The branch that playback has left.
    Left,
}

/// What to write to storage. It takes the place of what was written before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Save {
    /// The history and the moment that playback continues from.
    pub history: Vec<u8>,
    /// Every control, for a build that cannot read the rest.
    pub settings: Vec<ControlChange>,
    /// The scene, for the same purpose.
    pub scene: Option<String>,
}

impl History {
    /// The start of a timeline, in the scene of this name.
    pub(crate) fn new(beginning: Beginning, scene: Option<String>) -> Self {
        let first = SceneMark {
            time: SampleTime(0),
            name: scene,
        };
        Self {
            beginning,
            current: Branch {
                scenes: vec![first],
                ..Branch::default()
            },
            origin: None,
        }
    }

    /// Reads what was saved: the history, and the moment that playback continues from.
    pub(crate) fn read(bytes: &[u8]) -> Result<(Self, SampleTime), OpenError> {
        let (history, position): (Self, _) = postcard::from_bytes(bytes)?;
        history.branches().try_for_each(Branch::check)?;
        Ok((history, position))
    }

    fn branches(&self) -> impl Iterator<Item = &Branch> {
        let left = self
            .origin
            .iter()
            .filter_map(|origin| origin.branch.as_ref());
        iter::once(&self.current).chain(left)
    }

    fn branches_mut(&mut self) -> impl Iterator<Item = &mut Branch> {
        let left = self
            .origin
            .iter_mut()
            .filter_map(|origin| origin.branch.as_mut());
        iter::once(&mut self.current).chain(left)
    }

    pub(crate) fn branch(&self, place: Place) -> Option<&Branch> {
        match place {
            Place::Current => Some(&self.current),
            Place::Left => self.origin.as_ref()?.branch.as_ref(),
        }
    }

    /// Makes a branch of its own of what follows, if the recorded timeline goes on after `time`.
    /// Returns whether it did.
    pub(crate) fn depart(&mut self, time: SampleTime) -> bool {
        if time >= self.current.end {
            return false;
        }
        if let Some(origin) = &mut self.origin {
            origin.branch.get_or_insert_with(|| self.current.clone());
        }
        self.current.cut(time);
        self.prune();
        true
    }

    /// Moves playback from one moment to a moment on one of the branches.
    pub(crate) fn go_to(&mut self, place: Place, from: SampleTime, settings: Settings) {
        let earlier = self.origin.take();
        let branch = match (place, earlier) {
            (
                Place::Left,
                Some(Origin {
                    branch: Some(left), ..
                }),
            ) => Some(std::mem::replace(&mut self.current, left)),
            // Going back again during a replay: the listener was at the later point.
            (_, Some(origin)) if origin.branch.is_none() && origin.time > from => {
                self.origin = Some(Origin {
                    late: None,
                    ..origin
                });
                return;
            }
            _ => None,
        };
        self.origin = Some(Origin {
            time: from,
            settings,
            branch,
            late: None,
        });
        self.prune();
    }

    /// Adds the music at the end of the current branch.
    pub(crate) fn keep(&mut self, snapshot: Snapshot) {
        let time = self.current.end;
        self.current.snapshots.push(Kept { time, snapshot });
        self.prune();
    }

    /// Forgets the snapshots that are too old, and what can only be reached through them.
    pub(crate) fn prune(&mut self) {
        for branch in self.branches_mut() {
            let end = branch.end;
            branch.snapshots.retain(|kept| kept.time + KEPT_FOR > end);
            branch.forget_unreachable();
        }
    }

    /// What to write so that playback can continue from this moment.
    pub(crate) fn save(&self, position: SampleTime, settings: Vec<ControlChange>) -> Save {
        let history = postcard::to_allocvec(&(self, position));
        Save {
            history: history.expect("the history can always be written"),
            settings,
            scene: self.current.scene_at(position).map(str::to_owned),
        }
    }
}

#[cfg(test)]
mod tests {
    use soundscape_engine::{
        Composition,
        event::Event,
        scenes::{Course, Scene, Setting},
    };

    use super::*;

    /// A history and the music that goes on after it.
    fn history() -> (History, Composition) {
        let (seed, controls) = (1, Scene::Everyday.controls());
        let mut history = History::new(Beginning { seed, controls }, None);
        let music = Composition::new(seed, controls);
        history.keep(music.snapshot());
        (history, music)
    }

    fn play(history: &mut History, music: &mut Composition, minutes: u64) {
        for _ in 0..minutes * MINUTE / SNAPSHOT_EVERY {
            let end = history.current.end + SNAPSHOT_EVERY;
            music.advance(end, &mut history.current.events);
            history.current.end = end;
            history.keep(music.snapshot());
        }
    }

    /// Goes back and leaves the timeline there.
    fn seek(history: &mut History, to: SampleTime) -> Composition {
        let from = history.current.end;
        let settings = Settings {
            set: Setting {
                controls: Scene::Everyday.controls(),
                course: Course::Free,
            },
            scene: None,
        };
        history.go_to(Place::Current, from, settings);
        assert!(history.depart(to));
        history.current.music_before(to)
    }

    fn kept(history: &History) -> Vec<usize> {
        let branches = history.branches();
        branches.map(|branch| branch.snapshots.len()).collect()
    }

    #[test]
    fn two_branches_reach_back_an_hour_and_stay_small() {
        /// For an hour, what is played silently before it, and both ends.
        const MOST: usize = 60 * 6 + 4 + 1;
        let (mut history, mut music) = history();
        play(&mut history, &mut music, 60);
        assert_eq!(history.current.start(), SampleTime(0));
        play(&mut history, &mut music, 40);
        assert_eq!(history.current.start().0, 40 * MINUTE);
        assert_eq!(kept(&history), [MOST]);

        // The oldest moment there is. What came before it is reached no more.
        let start = history.current.start();
        let mut music = seek(&mut history, start);
        play(&mut history, &mut music, 59);
        assert_eq!(history.current.start(), start);
        assert_eq!(kept(&history), [MOST - 6, MOST]);
        let size = history.save(start, Vec::new()).history.len();
        println!("two branches take {size} bytes");
        assert!(size < 2_000_000, "{size} bytes");

        // Another seek drops the first branch.
        let back = SampleTime(history.current.end.0 - 2 * MINUTE);
        let mut music = seek(&mut history, back);
        play(&mut history, &mut music, 1);
        assert_eq!(kept(&history), [MOST - 12, MOST - 6]);
    }

    #[test]
    fn an_old_timeline_begins_with_what_was_in_force() {
        let (mut history, mut music) = history();
        play(&mut history, &mut music, 70);
        let start = history.current.start();
        assert_eq!(start.0, 10 * MINUTE);
        let events = history.current.timeline().events;
        let old: Vec<_> = events.iter().filter(|e| e.time < start).collect();
        let count = |kind: fn(&Event) -> bool| old.iter().filter(|e| kind(&e.event)).count();
        assert_eq!(count(|e| matches!(e, Event::Tempo(_))), 1);
        assert_eq!(count(|e| matches!(e, Event::Harmony(_))), 1);
        assert!(
            count(|e| matches!(e, Event::NoteOn(_))) >= 1,
            "the drone is held"
        );
        assert_eq!(count(|e| matches!(e, Event::NoteOff { .. })), 0);
    }

    #[test]
    fn a_history_with_a_damaged_moment_is_refused() {
        let (mut history, mut music) = history();
        play(&mut history, &mut music, 2);
        let read = |history: &History| {
            let position = history.current.end;
            let read = History::read(&history.save(position, Vec::new()).history);
            read.map(|(history, position)| (history.current.end, position))
        };
        let end = history.current.end;
        assert_eq!(read(&history), Ok((end, end)));
        let nothing = postcard::from_bytes(&[0]).expect("an empty snapshot");
        history.current.snapshots[3].snapshot = nothing;
        assert!(matches!(read(&history), Err(OpenError::Snapshot(_))));
    }
}
