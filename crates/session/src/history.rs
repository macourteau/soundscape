use serde::{Deserialize, Serialize};
use soundscape_engine::{
    Composition,
    audio::SAMPLE_RATE,
    scenes::{ControlChange, Controls},
    time::SampleTime,
};

use crate::{
    branch::Branch,
    message::SceneMark,
    settings::{Action, Settings},
};

const MINUTE: u64 = 60 * SAMPLE_RATE as u64;

/// Time between two snapshots.
pub(crate) const SNAPSHOT_EVERY: u64 = 10 * SAMPLE_RATE as u64;

/// Time between two saves. A whole number of snapshots, so that there is one of the moment that is
/// saved.
pub(crate) const SAVE_EVERY: u64 = MINUTE;

/// How far back from its end a branch can be reached.
const REACH: u64 = 60 * MINUTE;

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
    /// It is damaged.
    #[error("the saved history is damaged: {0}")]
    Damaged(#[from] postcard::Error),
    /// Playback could not begin where it was, or not return to where it came from.
    #[error("the saved history does not lead to where playback was")]
    Unreachable,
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
        let returns = |origin: &Origin| {
            let branch = origin.branch.as_ref().unwrap_or(&history.current);
            branch.reaches(origin.time)
        };
        if history.current.reaches(position) && history.origin.as_ref().is_none_or(returns) {
            Ok((history, position))
        } else {
            Err(OpenError::Unreachable)
        }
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
    }

    /// Adds the music at the end of the current branch and forgets what is too old. While the branch
    /// plays, its music is written ahead of the sound, so what is added is one block past that end.
    /// `target` is where a seek under way goes to. It stays within reach, however long the listener
    /// takes to answer.
    pub(crate) fn keep(&mut self, music: Composition, target: Option<SampleTime>) {
        let time = self.current.end;
        self.current.snapshots.push(music);
        let earliest = SampleTime(time.0.saturating_sub(REACH));
        let earliest = target.map_or(earliest, |target| target.min(earliest));
        self.current.forget_before(earliest);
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
        history.keep(music.clone(), None);
        (history, music)
    }

    fn play(history: &mut History, music: &mut Composition, minutes: u64) {
        for _ in 0..minutes * MINUTE / SNAPSHOT_EVERY {
            let end = history.current.end + SNAPSHOT_EVERY;
            music.advance(end, &mut history.current.events);
            history.current.end = end;
            history.keep(music.clone(), None);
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
        history.current.music_before(to).clone()
    }

    fn left(history: &mut History) -> &mut Branch {
        let origin = history.origin.as_mut().expect("a seek");
        origin.branch.as_mut().expect("another branch")
    }

    fn kept(history: &mut History) -> [usize; 2] {
        [
            history.current.snapshots.len(),
            left(history).snapshots.len(),
        ]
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
        assert_eq!(history.current.snapshots.len(), MOST);

        // The oldest moment there is. What came before it is reached no more.
        let start = history.current.start();
        let mut music = seek(&mut history, start);
        play(&mut history, &mut music, 59);
        assert_eq!(history.current.start(), start);
        assert_eq!(kept(&mut history), [MOST - 6, MOST]);
        let size = history.save(start, Vec::new()).history.len();
        println!("two branches take {size} bytes");
        assert!(size < 2_000_000, "{size} bytes");

        // Another seek drops the first branch.
        let back = SampleTime(history.current.end.0 - 2 * MINUTE);
        let mut music = seek(&mut history, back);
        play(&mut history, &mut music, 1);
        assert_eq!(kept(&mut history), [MOST - 12, MOST - 6]);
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
    fn a_history_that_does_not_lead_to_both_ends_is_refused() {
        let (mut history, mut music) = history();
        play(&mut history, &mut music, 3);
        let mut music = seek(&mut history, SampleTime(MINUTE));
        play(&mut history, &mut music, 1);
        let read = |history: &History| {
            let position = history.current.end;
            let read = History::read(&history.save(position, Vec::new()).history);
            read.map(|(_, position)| position)
        };
        assert_eq!(read(&history), Ok(history.current.end));

        let branches: [fn(&mut History) -> &mut Branch; 2] = [|history| &mut history.current, left];
        for branch in branches {
            let mut damaged = history.clone();
            branch(&mut damaged).snapshots.clear();
            assert_eq!(read(&damaged), Err(OpenError::Unreachable));

            // What is left begins too late to prepare the sound for the end.
            let mut damaged = history.clone();
            let snapshots = &mut branch(&mut damaged).snapshots;
            snapshots.drain(..snapshots.len() - 2);
            assert_eq!(read(&damaged), Err(OpenError::Unreachable));
        }
    }
}
