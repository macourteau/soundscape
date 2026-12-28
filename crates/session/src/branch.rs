use std::mem::discriminant;

use serde::{Deserialize, Serialize};
use soundscape_engine::{
    Composition, Engine, Snapshot, SnapshotError,
    event::{Event, TimedEvent},
    scenes::Change,
    time::SampleTime,
};

use crate::{
    approach::LONGEST_LEAD,
    history::SNAPSHOT_EVERY,
    message::{Levels, LoggedChange, SceneMark, Timeline},
    settings::same_target,
};

/// The music at one moment, before the control changes logged for that moment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub(crate) time: SampleTime,
    pub(crate) snapshot: Snapshot,
}

/// One line of played time, with everything needed to show it and to play it again.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Branch {
    /// Everything since the start of the timeline, in order. Changes from `end` on are waiting to
    /// be replayed.
    pub(crate) log: Vec<LoggedChange>,
    /// The scene that the timeline began in, and then those that the listener went to. Like
    /// changes, they can wait to be replayed. There are few enough to show them all.
    pub(crate) scenes: Vec<SceneMark>,
    pub(crate) snapshots: Vec<Kept>,
    pub(crate) events: Vec<TimedEvent>,
    pub(crate) levels: Vec<Levels>,
    /// How far it has been played.
    pub(crate) end: SampleTime,
}

impl Branch {
    /// Whether a control changes after this moment. What changes at the moment itself is in force
    /// there.
    pub(crate) fn changes_after(&self, time: SampleTime) -> bool {
        self.log.last().is_some_and(|last| last.time > time)
    }

    /// The scene at a moment, with what is logged for it.
    pub(crate) fn scene_at(&self, time: SampleTime) -> Option<&str> {
        let next = self.scenes.partition_point(|mark| mark.time <= time);
        let mark = self.scenes[..next].last()?;
        mark.name.as_deref()
    }

    /// The scene before the one at a moment.
    pub(crate) fn scene_before(&self, time: SampleTime) -> Option<&str> {
        let next = self.scenes.partition_point(|mark| mark.time <= time);
        let mark = self.scenes[..next].iter().nth_back(1)?;
        mark.name.as_deref()
    }

    /// Makes one change. Later changes of the same thing are not replayed.
    pub(crate) fn set(&mut self, time: SampleTime, change: Change) {
        self.log
            .retain(|logged| logged.time < time || !same_target(&logged.change, &change));
        let index = self.log.partition_point(|logged| logged.time <= time);
        self.log.insert(index, LoggedChange { time, change });
    }

    /// Drops the changes and scenes that begin at this moment or later, but never the scene that
    /// the timeline began in. `keeps` picks changes of this moment that stay.
    pub(crate) fn clear_from(&mut self, time: SampleTime, keeps: impl Fn(&Change) -> bool) {
        self.log
            .retain(|logged| logged.time < time || logged.time == time && keeps(&logged.change));
        let first = self.scenes.partition_point(|mark| mark.time < time);
        self.scenes.truncate(first.max(1));
    }

    /// Forgets what was played from this moment on. Logged changes stay, and are waiting again.
    pub(crate) fn cut(&mut self, time: SampleTime) {
        self.events.retain(|timed| timed.time < time);
        self.levels.retain(|levels| levels.time < time);
        self.snapshots.retain(|kept| kept.time <= time);
        self.end = time;
    }

    /// The earliest moment that can be reached. Unless it is the beginning, the sound has to be
    /// prepared before it.
    pub(crate) fn start(&self) -> SampleTime {
        match self.snapshots.first() {
            Some(kept) if kept.time > SampleTime(0) => kept.time + LONGEST_LEAD,
            Some(kept) => kept.time,
            None => self.end,
        }
    }

    /// The music at the last snapshot up to a moment that is not before the first one.
    pub(crate) fn music_before(&self, time: SampleTime) -> Composition {
        let next = self.snapshots.partition_point(|kept| kept.time <= time);
        let last = &self.snapshots[next - 1];
        Composition::restore(&last.snapshot).expect("a history that was read has been checked")
    }

    /// Finds out whether every snapshot can be read.
    pub(crate) fn check(&self) -> Result<(), SnapshotError> {
        let restore = |kept: &Kept| Composition::restore(&kept.snapshot).map(drop);
        self.snapshots.iter().try_for_each(restore)
    }

    /// Forgets what nobody needs to reach this moment or a later one. Events that were still in force
    /// then stay, and all changes, from which the timeline can be computed again.
    pub(crate) fn forget_before(&mut self, time: SampleTime) {
        // The sound may begin at the last snapshot before its longest lead.
        self.snapshots
            .retain(|kept| kept.time + (LONGEST_LEAD + SNAPSHOT_EVERY) > time);
        let start = self.start();
        self.levels.retain(|levels| levels.time >= start);

        let old = self.events.partition_point(|timed| timed.time < start);
        let mut in_force: Vec<TimedEvent> = Vec::new();
        for timed in self.events.drain(..old) {
            in_force.retain(|earlier| !ends(&timed.event, &earlier.event));
            if !matches!(timed.event, Event::NoteOff { .. }) {
                in_force.push(timed);
            }
        }
        self.events.splice(0..0, in_force);
    }

    /// The changes and the scenes of the recorded part.
    pub(crate) fn recorded(&self) -> (&[LoggedChange], &[SceneMark]) {
        let changes = self.log.partition_point(|logged| logged.time < self.end);
        let scenes = self.scenes.partition_point(|mark| mark.time < self.end);
        (&self.log[..changes], &self.scenes[..scenes])
    }

    /// The recorded part, for the page, as far back as it can be reached.
    pub(crate) fn timeline(&self) -> Timeline {
        let (changes, scenes) = self.recorded();
        let old = changes.partition_point(|logged| logged.time < self.start());
        Timeline {
            end: self.end,
            events: self.events.clone(),
            changes: changes[old..].to_vec(),
            scenes: scenes.to_vec(),
            levels: self.levels.clone(),
        }
    }
}

/// The part of a log for one moment.
pub(crate) fn changes_at(log: &[LoggedChange], time: SampleTime) -> &[LoggedChange] {
    let from = log.partition_point(|logged| logged.time < time);
    let to = log.partition_point(|logged| logged.time <= time);
    &log[from..to]
}

/// Plays the next block, with the changes logged for its start.
///
/// # Panics
///
/// When one of those changes is invalid.
pub fn play(engine: &mut Engine, log: &[LoggedChange]) {
    for logged in changes_at(log, engine.time()) {
        engine
            .apply(logged.change)
            .expect("only valid changes are logged");
    }
    engine.render();
}

/// Whether an earlier event is no longer in force after this one.
fn ends(event: &Event, earlier: &Event) -> bool {
    match (event, earlier) {
        (Event::NoteOff { id, .. }, Event::NoteOn(note)) => note.id == *id,
        (Event::NoteOn(_), _) => false,
        (Event::Instrument { element: a, .. }, Event::Instrument { element: b, .. }) => a == b,
        _ => discriminant(event) == discriminant(earlier),
    }
}
