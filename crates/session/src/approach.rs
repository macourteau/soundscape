use std::collections::BTreeMap;

use soundscape_engine::{Engine, Snapshot, time::SampleTime};

use crate::{
    branch::{Branch, Kept, SnapshotId, play},
    message::LoggedChange,
};

/// Snapshots at hand.
pub(crate) type Memory = BTreeMap<SnapshotId, Snapshot>;

/// An engine on its way to a moment of the history.
///
/// It starts from the last snapshot before that moment and plays silently up to it. The session
/// carries out one small step at a time, so that live playback can go first.
#[derive(Debug)]
pub struct Approach {
    target: SampleTime,
    log: Vec<LoggedChange>,
    /// Snapshots to start from. The last one is the best.
    candidates: Vec<Kept>,
    stage: Stage,
}

#[derive(Debug)]
enum Stage {
    Starting,
    Loading(SnapshotId),
    Playing {
        from: SampleTime,
        engine: Box<Engine>,
    },
}

/// What a step of an [`Approach`] led to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// There is more to do.
    More,
    /// This snapshot has to be read from storage and given to [`Approach::supply`].
    Load(SnapshotId),
    /// Nothing can be done before the snapshot arrives.
    Waiting,
    /// The engine is there.
    Arrived,
    /// No snapshot could be read.
    Lost,
}

impl Approach {
    pub(crate) fn new(branch: &Branch, target: SampleTime) -> Self {
        let candidates = branch.snapshots.iter().copied();
        Self {
            target,
            log: branch.log.clone(),
            candidates: candidates.filter(|kept| kept.time <= target).collect(),
            stage: Stage::Starting,
        }
    }

    /// Does a small part of the work.
    pub(crate) fn step(&mut self, memory: &Memory) -> Step {
        match &mut self.stage {
            Stage::Loading(_) => Step::Waiting,
            Stage::Starting => {
                let Some(best) = self.candidates.pop() else {
                    return Step::Lost;
                };
                if let Some(snapshot) = memory.get(&best.id) {
                    self.start(snapshot);
                    return Step::More;
                }
                self.stage = Stage::Loading(best.id);
                Step::Load(best.id)
            }
            Stage::Playing { engine, .. } => {
                if engine.time() < self.target {
                    play(engine, &self.log);
                }
                if engine.time() < self.target {
                    Step::More
                } else {
                    Step::Arrived
                }
            }
        }
    }

    /// Hands over a snapshot that was asked for, or nothing if it cannot be read. An earlier one
    /// is used then. Returns false if the one that was asked for is missing or damaged.
    pub fn supply(&mut self, id: SnapshotId, snapshot: Option<&Snapshot>) -> bool {
        if !matches!(self.stage, Stage::Loading(wanted) if wanted == id) {
            return true;
        }
        self.stage = Stage::Starting;
        snapshot.is_some_and(|snapshot| self.start(snapshot))
    }

    /// Starts from this snapshot, unless it is damaged. Returns whether it did.
    fn start(&mut self, snapshot: &Snapshot) -> bool {
        let Ok(engine) = Engine::restore(snapshot) else {
            return false;
        };
        self.stage = Stage::Playing {
            from: engine.time(),
            engine: Box::new(engine),
        };
        true
    }

    /// The moment it goes to, the start of a block.
    #[must_use]
    pub const fn target(&self) -> SampleTime {
        self.target
    }

    pub(crate) const fn is_loading(&self) -> bool {
        matches!(self.stage, Stage::Loading(_))
    }

    /// How much of the way is done, in percent.
    pub(crate) fn percent(&self) -> u8 {
        match &self.stage {
            Stage::Playing { from, engine } => {
                let (done, whole) = (engine.time() - *from, self.target - *from);
                (done * 100).checked_div(whole).unwrap_or(100) as u8
            }
            Stage::Starting | Stage::Loading(_) => 0,
        }
    }

    /// The engine, once it has arrived.
    #[must_use]
    pub fn engine(&self) -> Option<&Engine> {
        match &self.stage {
            Stage::Playing { engine, .. } if engine.time() == self.target => Some(engine),
            _ => None,
        }
    }

    /// The engine once it has arrived, and the control changes that follow from there on.
    #[must_use]
    pub fn finish(mut self) -> Option<(Engine, Vec<LoggedChange>)> {
        self.engine()?;
        let Stage::Playing { engine, .. } = self.stage else {
            return None;
        };
        self.log.retain(|logged| logged.time >= self.target);
        Some((*engine, self.log))
    }
}
