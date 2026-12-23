use std::mem;

use serde::Serialize;
use soundscape_engine::{
    Engine, Snapshot, SnapshotError,
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    element::Element,
    scenes::{ControlChange, Controls},
    time::SampleTime,
};

use crate::{
    approach::{Approach, Step},
    branch::{SnapshotId, changes_at, play},
    fade::Fade,
    history::{History, Late, Place, SAVE_EVERY, SNAPSHOT_EVERY, Save},
    message::{Command, CommandError, Levels, Offer, Reach, SeekChoice, SeekProgress, Update},
    plan::Plan,
    settings,
};

const SECOND: u64 = SAMPLE_RATE as u64;

/// Fade to a moment with other settings, or of another branch.
const LONG_FADE: u64 = 4 * SECOND;

/// Fade to a moment after which no control changed.
const SHORT_FADE: u64 = SECOND;

/// Live playback, its history, and the way back.
///
/// The host calls [`render`](Self::render) whenever playback needs audio and [`work`](Self::work)
/// in the time left over. After either, and after a command, it collects the
/// [updates](Self::take_updates) and the [saves](Self::take_saves).
#[derive(Debug)]
pub struct Session {
    /// It has not been given the changes logged for its next block yet.
    engine: Engine,
    history: History,
    seek: Option<Seek>,
    fade: Option<Fade>,
    plan: Plan,
    paused: bool,
    saving: bool,
    /// Frames rendered.
    frame: u64,
    output: StereoBlock,
    shown: Shown,
    updates: Vec<Update>,
    saves: Vec<Save>,
}

/// A seek that has not moved playback yet.
#[derive(Debug)]
struct Seek {
    place: Place,
    approach: Approach,
    choice: Option<SeekChoice>,
    /// Whether the listener could not be asked.
    unasked: bool,
    /// What the listener has changed since the choice was made.
    touched: Vec<ControlChange>,
    fade: u64,
}

/// What the page was told last.
#[derive(Debug)]
struct Shown {
    controls: Controls,
    seek: Option<SeekProgress>,
    offer: Option<Offer>,
    reach: Option<Reach>,
}

/// What a step of background work led to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Work {
    /// There is more to do.
    More,
    /// There is nothing to do.
    Done,
    /// This snapshot has to be read from storage and given to [`Session::supply`].
    Load(SnapshotId),
    /// Playback has moved while it was paused. Audio that has not been heard yet must be dropped.
    Moved,
}

/// A saved timeline could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    /// The history is damaged.
    #[error("the saved history is damaged: {0}")]
    History(#[from] postcard::Error),
    /// The state is damaged.
    #[error(transparent)]
    Snapshot(#[from] SnapshotError),
}

impl Session {
    /// A new timeline with these controls. `saving` says whether the host has a place for
    /// [saves](Self::take_saves).
    #[must_use]
    pub fn new(seed: u32, controls: Controls, saving: bool) -> Self {
        let mut session = Self::with(Engine::new(seed, controls), History::default(), saving);
        session.keep_history();
        session.tell();
        session
    }

    /// Continues a timeline from what the same build saved: the history and the snapshot at its
    /// position.
    ///
    /// # Errors
    ///
    /// When either is damaged.
    pub fn open(history: &[u8], position: &Snapshot) -> Result<Self, OpenError> {
        let engine = Engine::restore(position)?;
        let mut session = Self::with(engine, History::read(history)?, true);
        // The sound was in full swing.
        session.fade = Some(Fade::new(None, LONG_FADE));
        session.history.prune();
        session.tell();
        Ok(session)
    }

    fn with(engine: Engine, history: History, saving: bool) -> Self {
        let time = engine.time();
        let controls = *engine.controls();
        let end = history.current.end;
        Self {
            updates: vec![
                Update::Timeline(history.current.timeline()),
                Update::Controls(settings::all(&controls)),
                Update::Moved {
                    frame: 0,
                    time,
                    dropped: false,
                },
            ],
            engine,
            history,
            seek: None,
            fade: None,
            plan: Plan::from(end),
            paused: true,
            saving,
            frame: 0,
            output: StereoBlock::SILENCE,
            shown: Shown {
                controls,
                seek: None,
                offer: None,
                reach: None,
            },
            saves: Vec::new(),
        }
    }

    /// The moment that the next block starts at.
    #[must_use]
    pub const fn time(&self) -> SampleTime {
        self.engine.time()
    }

    /// The controls for the next block.
    fn controls(&self) -> Controls {
        with_changes(*self.engine.controls(), self.pending())
    }

    /// The changes that take effect with the next block.
    fn pending(&self) -> impl Iterator<Item = ControlChange> {
        let logged = changes_at(&self.history.current.log, self.time());
        logged.iter().map(|logged| logged.change)
    }

    /// Carries out a command. A control change takes effect in the next block.
    ///
    /// # Errors
    ///
    /// When the command is invalid or makes no sense at this moment. Nothing changes then.
    pub fn execute(&mut self, command: Command) -> Result<(), CommandError> {
        match command {
            Command::SetControl(change) => {
                self.controls().apply(change)?;
                if let Some(seek) = &mut self.seek
                    && seek.choice.is_some()
                {
                    seek.touched.push(change);
                }
                self.set(change);
            }
            Command::SetPaused(paused) => self.paused = paused,
            Command::Seek { to, hidden } => self.seek(to, hidden),
            Command::Choose(choice) => self.choose(choice)?,
            Command::CancelSeek => {
                self.seek.take().ok_or(CommandError::NoSeek)?;
            }
            Command::Return => self.go_back()?,
        }
        self.tell();
        Ok(())
    }

    /// Produces the next block of live playback.
    pub fn render(&mut self) -> &StereoBlock {
        if self.can_move() {
            self.move_playback(false);
        }
        let time = self.time();
        let is_new = time >= self.history.current.end;
        if is_new {
            let logged = changes_at(&self.history.current.log, time);
            let changes = logged.iter().copied().map(Update::Change);
            self.updates.extend(changes);
        }
        play(&mut self.engine, &self.history.current.log);
        if is_new {
            self.record(time);
        }
        self.keep_history();
        self.catch_up();
        let news = self.plan.extend(self.time(), &self.history.current.log);
        self.updates.extend(news);

        self.frame += BLOCK as u64;
        match &mut self.fade {
            Some(fade) => {
                if !fade.mix(self.engine.output(), &mut self.output) {
                    self.fade = None;
                }
            }
            None => self.output.clone_from(self.engine.output()),
        }
        self.tell();
        &self.output
    }

    /// Adds the block that was just played to the recorded timeline.
    fn record(&mut self, time: SampleTime) {
        let branch = &mut self.history.current;
        branch.end = self.engine.time();
        branch.events.extend_from_slice(self.engine.events());
        let events = self.engine.events().iter().copied();
        self.updates.extend(events.map(Update::Event));
        if time.0.is_multiple_of(SECOND) {
            let level = |element| (self.engine.level(element) * 1000.0).round() as u16;
            let levels = Levels {
                time,
                levels: Element::ALL.map(level),
            };
            branch.levels.push(levels);
            self.updates.push(Update::Levels(levels));
        }
    }

    fn keep_history(&mut self) {
        let time = self.time();
        let kept = &self.history.current.snapshots;
        let is_new =
            time == self.history.current.end && kept.last().map(|kept| kept.time) != Some(time);
        if is_new && time.0.is_multiple_of(SNAPSHOT_EVERY) {
            self.history.keep(self.engine.snapshot());
        }
        if self.saving && time.0.is_multiple_of(SAVE_EVERY) {
            let mut settings = settings::all(&self.controls());
            // An element without any instrument cannot be given that as a choice.
            settings.retain(|change| {
                !matches!(change, ControlChange::Instruments { allowed, .. } if allowed.is_empty())
            });
            self.saves.extend(self.history.save(time, settings));
        }
    }

    /// Does a small part of what can wait, well under a millisecond of work.
    pub fn work(&mut self) -> Work {
        let work = self.next_step();
        self.tell();
        work
    }

    /// Whether [`work`](Self::work) has something to do.
    #[must_use]
    pub fn has_work(&self) -> bool {
        let seeks = |seek: &Seek| {
            !seek.approach.is_loading()
                && (seek.approach.engine().is_none() || (self.paused && seek.choice.is_some()))
        };
        !self.plan.is_valid() || self.seek.as_ref().is_some_and(seeks)
    }

    fn next_step(&mut self) -> Work {
        if !self.plan.is_valid() {
            self.renew_plan();
            return Work::More;
        }
        let Some(seek) = &mut self.seek else {
            return Work::Done;
        };
        match seek.approach.step(&self.history.memory) {
            Step::More => Work::More,
            Step::Load(id) => Work::Load(id),
            Step::Lost => {
                self.seek = None;
                self.updates.push(Update::SeekFailed);
                Work::Done
            }
            Step::Arrived if self.paused && seek.choice.is_some() => {
                // Nobody hears the fade that may be going on.
                self.fade = None;
                self.move_playback(true);
                Work::Moved
            }
            Step::Waiting | Step::Arrived => Work::Done,
        }
    }

    fn renew_plan(&mut self) {
        let branch = &self.history.current;
        let news = self.plan.renew(&self.engine, &branch.log, branch.end);
        self.updates.extend(news);
    }

    /// Hands over a snapshot from storage, or nothing if it cannot be read.
    pub fn supply(&mut self, id: SnapshotId, snapshot: Option<&Snapshot>) {
        if snapshot.is_none() {
            self.history.forget(id);
        }
        if let Some(seek) = &mut self.seek {
            seek.approach.supply(id, snapshot);
        }
        self.tell();
    }

    /// Tells the session that nothing more can be saved, or read from storage.
    pub fn stop_saving(&mut self) {
        self.saving = false;
        self.saves.clear();
        self.history.forget_stored();
        self.tell();
    }

    /// Hands over everything that happened since the last call, in order.
    pub fn take_updates(&mut self) -> Vec<Update> {
        mem::take(&mut self.updates)
    }

    /// Hands over what is to be written to storage, in order. Each one is a single transaction.
    pub fn take_saves(&mut self) -> Vec<Save> {
        mem::take(&mut self.saves)
    }

    /// Prepares an engine at a moment of the timeline as shown, for an export.
    /// [`step_towards`](Self::step_towards) does the work.
    #[must_use]
    pub fn approach(&self, time: SampleTime) -> Approach {
        Approach::new(&self.history.current, self.reachable(time))
    }

    /// Does a small part of what an [`Approach`] needs.
    pub fn step_towards(&self, approach: &mut Approach) -> Step {
        approach.step(&self.history.memory)
    }

    /// Where the recorded part of the timeline as shown ends.
    #[must_use]
    pub const fn recorded_end(&self) -> SampleTime {
        self.history.current.end
    }

    /// The closest moment that playback can move to: the start of a block of the timeline.
    fn reachable(&self, time: SampleTime) -> SampleTime {
        let branch = &self.history.current;
        let time = time.clamp(branch.start(), branch.end);
        SampleTime(time.0 - time.0 % BLOCK as u64)
    }

    fn seek(&mut self, to: SampleTime, hidden: bool) {
        let target = self.reachable(to);
        let branch = &self.history.current;
        let changes = branch.changes_from(target.min(self.time()));
        self.seek = Some(Seek {
            place: Place::Current,
            approach: Approach::new(branch, target),
            choice: (hidden || !changes).then_some(SeekChoice::ReplayChanges),
            unasked: hidden && changes,
            touched: Vec::new(),
            fade: if changes { LONG_FADE } else { SHORT_FADE },
        });
    }

    fn go_back(&mut self) -> Result<(), CommandError> {
        let origin = self.history.origin.as_ref();
        let origin = origin.ok_or(CommandError::NoReturn)?;
        let (place, branch) = match &origin.branch {
            Some(branch) => (Place::Left, branch),
            None => (Place::Current, &self.history.current),
        };
        self.seek = Some(Seek {
            place,
            approach: Approach::new(branch, origin.time),
            choice: Some(SeekChoice::ReplayChanges),
            unasked: false,
            touched: Vec::new(),
            fade: LONG_FADE,
        });
        Ok(())
    }

    fn choose(&mut self, choice: SeekChoice) -> Result<(), CommandError> {
        if let Some(seek) = &mut self.seek
            && seek.choice.is_none()
        {
            seek.choice = Some(choice);
            return Ok(());
        }
        let origin = self.history.origin.as_mut();
        let origin = origin.ok_or(CommandError::NoChoice)?;
        let late = origin.late.take().ok_or(CommandError::NoChoice)?;
        let settings = match choice {
            SeekChoice::ReplayChanges => return Ok(()),
            SeekChoice::KeepCurrent => origin.settings,
            SeekChoice::RestoreEarlier => late.earlier,
        };
        self.settle(with_changes(settings, late.touched));
        Ok(())
    }

    /// Whether everything is ready for playback to move. A fade ends first, so that never more
    /// than two engines are heard.
    fn can_move(&self) -> bool {
        let ready = |seek: &Seek| seek.choice.is_some() && seek.approach.engine().is_some();
        self.fade.is_none() && self.seek.as_ref().is_some_and(ready)
    }

    /// Continues playback at the target of the seek.
    fn move_playback(&mut self, dropped: bool) {
        let Some(seek) = self.seek.take() else {
            return;
        };
        let Some((engine, _)) = seek.approach.finish() else {
            return;
        };
        if !self.plan.is_valid() {
            // The page goes on showing what comes after the recorded timeline.
            self.renew_plan();
        }
        let (from, settings) = (self.time(), self.controls());
        let old = mem::replace(&mut self.engine, engine);
        if !dropped {
            self.fade = Some(Fade::new(Some(Box::new(old)), seek.fade));
        }
        self.history.go_to(seek.place, from, settings);
        self.plan.invalidate();
        self.updates.push(Update::Moved {
            frame: self.frame,
            time: self.time(),
            dropped,
        });
        if seek.place == Place::Left {
            let timeline = self.history.current.timeline();
            self.plan = Plan::from(timeline.end);
            self.updates.push(Update::Timeline(timeline));
        }

        let earlier = *self.engine.controls();
        match seek.choice {
            Some(SeekChoice::KeepCurrent) => self.settle(settings),
            Some(SeekChoice::RestoreEarlier) => self.settle(with_changes(earlier, seek.touched)),
            Some(SeekChoice::ReplayChanges) | None => {
                if seek.unasked
                    && let Some(origin) = &mut self.history.origin
                {
                    origin.late = Some(Late {
                        earlier,
                        touched: Vec::new(),
                    });
                }
                for change in seek.touched {
                    self.set(change);
                }
            }
        }
        self.catch_up();
    }

    /// Changes one control now. Logged changes of the other controls are still replayed.
    fn set(&mut self, change: ControlChange) {
        self.depart();
        let time = self.time();
        self.history.current.set(time, change);
        let origin = self.history.origin.as_mut();
        if let Some(late) = origin.and_then(|origin| origin.late.as_mut()) {
            late.touched.push(change);
        }
        self.plan.invalidate();
    }

    /// Changes every control to these values and replays nothing more.
    fn settle(&mut self, controls: Controls) {
        self.depart();
        let time = self.time();
        let changes = settings::between(self.engine.controls(), &controls);
        self.history.current.settle(time, changes);
        self.plan.invalidate();
    }

    /// Starts a branch here, if this is on the recorded timeline.
    fn depart(&mut self) {
        let time = self.time();
        if !self.history.depart(time) {
            return;
        }
        self.plan = Plan::from(time);
        self.updates.push(Update::Cut(time));
        // A seek to a later moment goes to the branch that was left.
        if let Some(seek) = &mut self.seek
            && seek.place == Place::Current
            && seek.approach.target() > time
        {
            if self.history.branch(Place::Left).is_some() {
                seek.place = Place::Left;
            } else {
                self.seek = None;
            }
        }
    }

    /// Lets go of where the last seek started, once playback has reached that moment again.
    fn catch_up(&mut self) {
        let Some(origin) = &self.history.origin else {
            return;
        };
        let on_its_way = self
            .seek
            .as_ref()
            .is_some_and(|seek| seek.place == Place::Left);
        if self.time() >= origin.time && !on_its_way {
            if origin.branch.is_none() {
                // The listener wanted to be where playback is by itself.
                let there = origin.time;
                self.seek.take_if(|seek| seek.approach.target() == there);
            }
            self.history.origin = None;
            self.history.prune();
        }
    }

    /// Tells the page what is different from what it was told last.
    fn tell(&mut self) {
        let controls = self.controls();
        let changes = settings::between(&self.shown.controls, &controls);
        if !changes.is_empty() {
            self.shown.controls = controls;
            self.updates.push(Update::Controls(changes));
        }
        let seek = self.seek.as_ref().map(|seek| SeekProgress {
            target: seek.approach.target(),
            asking: seek.choice.is_none(),
            percent: seek.approach.percent(),
        });
        if seek != self.shown.seek {
            self.shown.seek = seek;
            self.updates.push(Update::Seek(seek));
        }
        let origin = self.history.origin.as_ref();
        let offer = origin.map(|origin| Offer {
            origin: origin.time,
            choices: origin.late.is_some(),
        });
        if offer != self.shown.offer {
            self.shown.offer = offer;
            self.updates.push(Update::Offer(offer));
        }
        let reach = Some(Reach {
            earliest: self.history.current.start(),
            saved: self.saving,
        });
        if reach != self.shown.reach {
            self.shown.reach = reach;
            self.updates.extend(reach.map(Update::Reach));
        }
    }
}

/// These controls after some changes.
fn with_changes(
    mut controls: Controls,
    changes: impl IntoIterator<Item = ControlChange>,
) -> Controls {
    for change in changes {
        controls
            .apply(change)
            .expect("only valid changes are logged");
    }
    controls
}
