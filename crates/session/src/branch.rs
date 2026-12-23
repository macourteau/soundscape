use std::mem::discriminant;

use serde::{Deserialize, Serialize};
use soundscape_engine::{
    Engine,
    event::{Event, TimedEvent},
    scenes::ControlChange,
    time::SampleTime,
};

use crate::{
    message::{Levels, LoggedChange, Timeline},
    settings::same_control,
};

/// Names a snapshot. Never used twice in one session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(transparent)]
pub struct SnapshotId(pub u32);

/// Where to find the state at one moment, before the control changes logged for that moment.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub(crate) time: SampleTime,
    pub(crate) id: SnapshotId,
}

/// One line of played time, with everything needed to show it and to play it again.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Branch {
    /// In order of time. Changes from `end` on are waiting to be replayed.
    pub(crate) log: Vec<LoggedChange>,
    pub(crate) snapshots: Vec<Kept>,
    pub(crate) events: Vec<TimedEvent>,
    pub(crate) levels: Vec<Levels>,
    /// How far it has been played.
    pub(crate) end: SampleTime,
}

impl Branch {
    /// Whether a control changes at this moment or later.
    pub(crate) fn changes_from(&self, time: SampleTime) -> bool {
        self.log.last().is_some_and(|last| last.time >= time)
    }

    /// Changes a control. Later changes of the same control are not replayed.
    pub(crate) fn set(&mut self, time: SampleTime, change: ControlChange) {
        self.log
            .retain(|logged| logged.time < time || !same_control(&logged.change, &change));
        let index = self.log.partition_point(|logged| logged.time <= time);
        self.log.insert(index, LoggedChange { time, change });
    }

    /// Replaces every change from this moment on.
    pub(crate) fn settle(&mut self, time: SampleTime, changes: Vec<ControlChange>) {
        self.log.retain(|logged| logged.time < time);
        let changes = changes.into_iter();
        self.log
            .extend(changes.map(|change| LoggedChange { time, change }));
    }

    /// Forgets what was played from this moment on. Logged changes stay, and are waiting again.
    pub(crate) fn cut(&mut self, time: SampleTime) {
        self.events.retain(|timed| timed.time < time);
        self.levels.retain(|levels| levels.time < time);
        self.snapshots.retain(|kept| kept.time <= time);
        self.end = time;
    }

    /// The earliest moment that can be reached.
    pub(crate) fn start(&self) -> SampleTime {
        self.snapshots.first().map_or(self.end, |kept| kept.time)
    }

    /// Forgets what came before the first snapshot, except events that were still in force.
    pub(crate) fn forget_unreachable(&mut self) {
        let start = self.start();
        self.log.retain(|logged| logged.time >= start);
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

    /// The recorded part, for the page.
    pub(crate) fn timeline(&self) -> Timeline {
        let recorded = self.log.partition_point(|logged| logged.time < self.end);
        Timeline {
            end: self.end,
            events: self.events.clone(),
            changes: self.log[..recorded].to_vec(),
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
