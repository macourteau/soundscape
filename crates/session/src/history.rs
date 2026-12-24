use std::{collections::BTreeSet, iter};

use serde::{Deserialize, Serialize};
use soundscape_engine::{
    Snapshot,
    audio::SAMPLE_RATE,
    scenes::{ControlChange, Controls},
    time::SampleTime,
};

use crate::{
    approach::Memory,
    branch::{Branch, Kept, SnapshotId},
    message::SceneMark,
    settings::{Action, Settings},
};

const MINUTE: u64 = 60 * SAMPLE_RATE as u64;

/// Time between two snapshots.
pub(crate) const SNAPSHOT_EVERY: u64 = 10 * SAMPLE_RATE as u64;

/// Time between two saves. A whole number of snapshots.
pub(crate) const SAVE_EVERY: u64 = MINUTE;

/// How long before the end of a branch its snapshots are kept in memory. One interval more than
/// what the page promises, because the snapshot has to come before the moment that is asked for.
const IN_MEMORY: u64 = 5 * MINUTE + SNAPSHOT_EVERY;

/// The same for storage.
const IN_STORAGE: u64 = 60 * MINUTE + SAVE_EVERY;

/// Everything about the past: the current branch, the one before it and their snapshots.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct History {
    pub(crate) beginning: Beginning,
    pub(crate) current: Branch,
    /// None once playback has caught up with it.
    pub(crate) origin: Option<Origin>,
    /// Snapshots that are in storage.
    stored: BTreeSet<SnapshotId>,
    next_id: u32,
    #[serde(skip)]
    pub(crate) memory: Memory,
}

/// What every branch began with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Beginning {
    pub(crate) seed: u32,
    pub(crate) controls: Controls,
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

/// What to write to storage, all in one transaction, so that a crash cannot separate a snapshot
/// from its log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Save {
    /// The history, without its snapshots.
    pub history: Vec<u8>,
    /// The snapshot that playback continues from.
    pub position: SnapshotId,
    /// That snapshot, unless it is in storage already.
    pub snapshot: Option<Snapshot>,
    /// Snapshots that are no longer needed.
    pub removed: Vec<SnapshotId>,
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
            stored: BTreeSet::new(),
            next_id: 0,
            memory: Memory::new(),
        }
    }

    /// Reads what was saved.
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, postcard::Error> {
        postcard::from_bytes(bytes)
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

    /// Adds the state at the end of the current branch.
    pub(crate) fn keep(&mut self, snapshot: Snapshot) {
        let id = SnapshotId(self.next_id);
        self.next_id += 1;
        let time = self.current.end;
        self.current.snapshots.push(Kept { time, id });
        self.memory.insert(id, snapshot);
        self.prune();
    }

    /// Forgets the snapshots that are too old, and what can only be reached through them.
    pub(crate) fn prune(&mut self) {
        let mut memory = std::mem::take(&mut self.memory);
        let mut recent = BTreeSet::new();
        let stored = std::mem::take(&mut self.stored);
        for branch in self.branches_mut() {
            let end = branch.end;
            let within = |kept: &Kept, window| kept.time + window > end;
            branch.snapshots.retain(|kept| {
                if within(kept, IN_MEMORY) && memory.contains_key(&kept.id) {
                    recent.insert(kept.id);
                    return true;
                }
                within(kept, IN_STORAGE) && stored.contains(&kept.id)
            });
            branch.forget_unreachable();
        }
        memory.retain(|id, _| recent.contains(id));
        self.memory = memory;
        self.stored = stored;
    }

    /// What to write so that playback can continue from this moment. None if there is no snapshot
    /// of it, because it could not be read back.
    pub(crate) fn save(&mut self, time: SampleTime, settings: Vec<ControlChange>) -> Option<Save> {
        let kept = &self.current.snapshots;
        let position = kept.iter().rfind(|kept| kept.time == time)?.id;
        let snapshot = if self.stored.contains(&position) {
            None
        } else {
            Some(self.memory.get(&position)?.clone())
        };
        self.stored.insert(position);

        let scene = self.current.scene_at(time).map(str::to_owned);
        let kept = self.branches().flat_map(|branch| &branch.snapshots);
        let needed: BTreeSet<_> = kept.map(|kept| kept.id).collect();
        let removed = self.stored.difference(&needed).copied().collect();
        self.stored.retain(|id| needed.contains(id));
        Some(Save {
            history: postcard::to_allocvec(self).expect("the history can always be written"),
            position,
            snapshot,
            removed,
            settings,
            scene,
        })
    }

    /// Forgets a snapshot that could not be read.
    pub(crate) fn forget(&mut self, id: SnapshotId) {
        self.stored.remove(&id);
        self.prune();
    }

    /// Forgets everything in storage.
    pub(crate) fn forget_stored(&mut self) {
        self.stored.clear();
        self.prune();
    }
}

#[cfg(test)]
mod tests {
    use soundscape_engine::scenes::{Course, Scene, Setting};

    use super::*;

    fn history() -> History {
        let controls = Scene::Everyday.controls();
        History::new(Beginning { seed: 1, controls }, None)
    }

    /// Plays on, with empty snapshots, and saves every minute.
    fn play(history: &mut History, minutes: u64, stored: &mut BTreeSet<SnapshotId>) {
        for _ in 0..minutes * MINUTE / SNAPSHOT_EVERY {
            history.current.end = history.current.end + SNAPSHOT_EVERY;
            history.keep(Snapshot::from_bytes(Vec::new()));
            if history.current.end.0.is_multiple_of(SAVE_EVERY) {
                let save = history
                    .save(history.current.end, Vec::new())
                    .expect("a snapshot of this moment");
                stored.extend(save.snapshot.map(|_| save.position));
                for id in save.removed {
                    assert!(stored.remove(&id), "removed once");
                }
            }
        }
    }

    fn seek(history: &mut History, to: SampleTime) {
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
    }

    #[test]
    fn two_branches_reach_back_an_hour_within_their_limits() {
        let mut history = history();
        let mut stored = BTreeSet::new();
        play(&mut history, 100, &mut stored);
        assert_eq!(history.current.start().0, 40 * MINUTE);
        assert_eq!((history.memory.len(), stored.len()), (31, 61));

        // The oldest moment there is. Both branches share what came before it.
        let start = history.current.start();
        seek(&mut history, start);
        play(&mut history, 59, &mut stored);
        assert_eq!(history.current.start(), start);
        assert_eq!((history.memory.len(), stored.len()), (62, 120));

        // Another seek drops the first branch, with its snapshots.
        let back = SampleTime(history.current.end.0 - 2 * MINUTE);
        seek(&mut history, back);
        play(&mut history, 1, &mut stored);
        assert_eq!(stored.len(), 61);
        for kept in history.branches().flat_map(|branch| &branch.snapshots) {
            assert!(stored.contains(&kept.id) || history.memory.contains_key(&kept.id));
        }
    }

    #[test]
    fn without_storage_five_minutes_remain() {
        let mut history = history();
        play(&mut history, 20, &mut BTreeSet::new());
        history.forget_stored();
        assert_eq!(history.current.start().0, 15 * MINUTE);
        assert_eq!(history.current.snapshots.len(), 31);
    }
}
