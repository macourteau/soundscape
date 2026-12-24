//! A host with a clock and time slices that the test controls, and an engine to compare with.

#![allow(dead_code, reason = "each test file uses a part of it")]

use std::collections::HashMap;

use soundscape_engine::{
    Engine, Snapshot,
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    element::Element,
    event::TimedEvent,
    scenes::{Amount, Change, ControlChange, Controls, LevelRange, Scene},
    time::{SampleTime, Tempo},
};
use soundscape_session::{Command, Save, SeekChoice, Session, SnapshotId, Update, Work};

/// Blocks in a second.
pub(crate) const SECOND: usize = SAMPLE_RATE as usize / BLOCK;

/// Seconds after a move until nothing of the earlier sound is heard.
pub(crate) const FADED: usize = 4;

/// No changes at all.
pub(crate) const UNCHANGED: &[(SampleTime, ControlChange)] = &[];

pub(crate) const SEED: u32 = 5;

pub(crate) fn seconds(count: u64) -> SampleTime {
    SampleTime(count * u64::from(SAMPLE_RATE))
}

pub(crate) fn brightness(thousandths: u16) -> ControlChange {
    ControlChange::Brightness(Amount::try_from(thousandths).expect("a valid amount"))
}

pub(crate) fn tempo(bpm: u32) -> ControlChange {
    ControlChange::Tempo(Tempo::from_bpm(bpm))
}

pub(crate) fn level(element: Element, thousandths: u16) -> ControlChange {
    let level = Amount::try_from(thousandths).expect("a valid amount");
    let range = LevelRange::new(level, level).expect("a valid range");
    ControlChange::Level { element, range }
}

/// Controls that take little time to render: only the drone, bass and bells play.
pub(crate) fn sparse() -> Controls {
    let mut controls = Scene::Everyday.controls();
    for element in [
        Element::Noise,
        Element::TunedNoise,
        Element::Pads,
        Element::Leads,
    ] {
        controls.apply(level(element, 0)).expect("a valid change");
    }
    controls
}

/// Browser storage that never fails, unless told to.
#[derive(Default, Clone)]
pub(crate) struct Storage {
    pub snapshots: HashMap<SnapshotId, Snapshot>,
    pub last: Option<Save>,
}

impl Storage {
    fn write(&mut self, save: Save) {
        let snapshot = save.snapshot.clone();
        self.snapshots
            .extend(snapshot.map(|snapshot| (save.position, snapshot)));
        for id in &save.removed {
            self.snapshots.remove(id);
        }
        self.last = Some(save);
    }

    pub(crate) fn open(&self) -> Session {
        let save = self.last.as_ref().expect("a save");
        let position = &self.snapshots[&save.position];
        Session::open(&save.history, position).expect("a readable save")
    }
}

/// Plays a session as a host does.
pub(crate) struct Host {
    pub session: Session,
    pub storage: Storage,
    pub updates: Vec<Update>,
}

impl Host {
    /// A session that is playing.
    pub(crate) fn new(controls: Controls) -> Self {
        Self::of(Session::new(
            SEED,
            controls,
            Some("Sparse".to_owned()),
            true,
        ))
    }

    pub(crate) fn of(session: Session) -> Self {
        let mut host = Self {
            session,
            storage: Storage::default(),
            updates: Vec::new(),
        };
        host.tell(Command::SetPaused(false));
        host
    }

    pub(crate) fn tell(&mut self, command: Command) {
        self.session.execute(command).expect("a valid command");
        self.collect();
    }

    pub(crate) fn set(&mut self, change: ControlChange) {
        self.tell(Command::SetControl(change));
    }

    pub(crate) fn seek(&mut self, second: u64) {
        let (to, hidden) = (seconds(second), false);
        self.tell(Command::Seek { to, hidden });
    }

    pub(crate) fn seek_hidden(&mut self, second: u64) {
        let (to, hidden) = (seconds(second), true);
        self.tell(Command::Seek { to, hidden });
    }

    pub(crate) fn choose(&mut self, choice: SeekChoice) {
        self.tell(Command::Choose(choice));
    }

    /// Renders live playback without any time left over for background work.
    pub(crate) fn play_blocks(&mut self, blocks: usize) -> Vec<StereoBlock> {
        let render = |_| {
            let block = self.session.render().clone();
            self.collect();
            block
        };
        (0..blocks).map(render).collect()
    }

    /// Renders live playback and does all background work in between.
    pub(crate) fn play(&mut self, seconds: usize) -> Vec<StereoBlock> {
        let mut audio = Vec::new();
        for _ in 0..seconds * SECOND {
            self.work();
            audio.extend(self.play_blocks(1));
        }
        self.work();
        audio
    }

    /// Does all background work there is.
    pub(crate) fn work(&mut self) {
        while self.step() != Work::Done {}
    }

    /// Does one step of background work.
    pub(crate) fn step(&mut self) -> Work {
        let work = self.session.work();
        if let Work::Load(id) = work {
            self.session.supply(id, self.storage.snapshots.get(&id));
        }
        self.collect();
        work
    }

    fn collect(&mut self) {
        for save in self.session.take_saves() {
            self.storage.write(save);
        }
        self.updates.extend(self.session.take_updates());
    }

    /// The last update that `pick` accepts.
    pub(crate) fn last<T>(&self, pick: impl Fn(&Update) -> Option<T>) -> T {
        self.updates.iter().rev().find_map(pick).expect("an update")
    }

    /// Checks that playback is somewhere and goes on exactly like an engine that was given these
    /// changes at these moments, in seconds.
    pub(crate) fn assert_sounds_like(
        &mut self,
        controls: Controls,
        changes: &[(SampleTime, impl Into<Change> + Copy)],
        for_seconds: usize,
    ) {
        let now = self.session.time();
        let mut engine = engine_at(controls, changes, now);
        for (index, heard) in self.play(for_seconds).iter().enumerate() {
            let expected = play_block(&mut engine, changes);
            assert_eq!(*heard, expected.0, "block {index} after {now:?}");
        }
    }
}

/// Plays one block with the changes for its moment.
pub(crate) fn play_block(
    engine: &mut Engine,
    changes: &[(SampleTime, impl Into<Change> + Copy)],
) -> (StereoBlock, Vec<TimedEvent>) {
    let now = engine.time();
    for (_, change) in changes.iter().filter(|(time, _)| *time == now) {
        engine.apply(*change).expect("a valid change");
    }
    engine.render();
    (engine.output().clone(), engine.events().to_vec())
}

/// An engine that was driven directly from the start to this moment.
pub(crate) fn engine_at(
    controls: Controls,
    changes: &[(SampleTime, impl Into<Change> + Copy)],
    time: SampleTime,
) -> Engine {
    let mut engine = Engine::new(SEED, controls);
    while engine.time() < time {
        play_block(&mut engine, changes);
    }
    engine
}
