use std::mem;

use serde::Serialize;
use soundscape_engine::{
    Engine, Snapshot, SnapshotError,
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    element::Element,
    scenes::{
        Change, ControlChange, Controls, Course, Moment, Scene, Setting, Steering, Temperature,
    },
    time::SampleTime,
};

use crate::{
    approach::{Approach, Step},
    branch::{SnapshotId, changes_at, play},
    fade::Fade,
    history::{Beginning, History, Late, Place, SAVE_EVERY, SNAPSHOT_EVERY, Save},
    message::{
        Command, CommandError, Levels, LoggedChange, Offer, Reach, SceneMark, SceneState,
        SeekChoice, SeekProgress, Update,
    },
    plan::Plan,
    replay::Replay,
    settings::{self, Action, Settings},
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
    /// What the listener has done since the choice was made.
    touched: Vec<Action>,
    fade: u64,
}

/// What the page was told last.
#[derive(Debug)]
struct Shown {
    controls: Controls,
    scene: Option<SceneState>,
    temperature: Option<Temperature>,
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
    /// A new timeline with these controls, in the scene of this name if it is known. `saving` says
    /// whether the host has a place for [saves](Self::take_saves).
    #[must_use]
    pub fn new(seed: u32, controls: Controls, scene: Option<String>, saving: bool) -> Self {
        let history = History::new(Beginning { seed, controls }, scene);
        let mut session = Self::with(Engine::new(seed, controls), history, saving);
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
        let controls = engine.steering().set().controls;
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
                scene: None,
                temperature: None,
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

    /// The engine's steering, with the changes that take effect with the next block.
    fn steering(&self) -> Steering {
        let time = self.time();
        let mut steering = self.engine.steering().clone();
        for logged in changes_at(&self.history.current.log, time) {
            let applied = steering.apply(logged.change, time);
            applied.expect("only valid changes are logged");
        }
        steering
    }

    /// The settings for the next block.
    fn settings(&self) -> Settings {
        self.settings_of(self.steering().set())
    }

    fn settings_of(&self, set: &Setting) -> Settings {
        let scene = self.history.current.scene_at(self.time());
        Settings {
            set: *set,
            scene: scene.map(str::to_owned),
        }
    }

    /// Carries out a command. A control change takes effect in the next block.
    ///
    /// # Errors
    ///
    /// When the command is invalid or makes no sense at this moment. Nothing changes then.
    pub fn execute(&mut self, command: Command) -> Result<(), CommandError> {
        match command {
            Command::SetControl(change) => {
                self.settings().set.controls.apply(change)?;
                self.act(Action::Control(change));
            }
            Command::ChangeScene { name, controls } => {
                let controls = scene_controls(&name, controls)?;
                let set = Setting {
                    controls,
                    course: Course::Free,
                };
                let scene = Some(name);
                self.act(Action::Scene(Settings { set, scene }));
            }
            Command::CancelSceneChange => {
                let steering = self.steering();
                let before = steering.before_scene_change();
                let set = *before.ok_or(CommandError::NoSceneChange)?;
                let scene = self.history.current.scene_before(self.time());
                let scene = scene.map(str::to_owned);
                self.act(Action::Scene(Settings { set, scene }));
            }
            Command::StayLikeThis => self.head(Course::Stay)?,
            Command::MoveOn => self.head(Course::MoveOn)?,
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

    /// Sets where the music goes from how it is now.
    fn head(&mut self, course: fn(Moment) -> Course) -> Result<(), CommandError> {
        let moment = self.engine.moment().ok_or(CommandError::NotBegun)?;
        self.act(Action::Course(course(moment)));
        Ok(())
    }

    /// Does something for the listener, and does it again where a seek under way goes to.
    fn act(&mut self, action: Action) {
        if let Some(seek) = &mut self.seek
            && seek.choice.is_some()
        {
            seek.touched.push(action.clone());
        }
        self.carry_out(action);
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
            let scenes = self.history.current.scenes.iter();
            let begun = scenes.filter(|mark| mark.time == time).cloned();
            self.updates.extend(begun.map(Update::SceneMark));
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
            let settings = settings::portable(&self.settings().set.controls);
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
        let mut is_readable = snapshot.is_some();
        if let Some(seek) = &mut self.seek {
            is_readable &= seek.approach.supply(id, snapshot);
        }
        if !is_readable {
            self.history.forget(id);
        }
        self.tell();
    }

    /// Tells the session that nothing more can be saved, or read from storage.
    pub fn stop_saving(&mut self) {
        self.saving = false;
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

    /// The recipe of the timeline as shown, from its beginning to where it is recorded.
    #[must_use]
    pub fn replay(&self) -> Replay {
        self.recipe(self.history.current.recorded())
    }

    /// The same recipe with the changes that wait to be played, so that it also leads to what comes
    /// next. For the case that the engine fails there.
    #[must_use]
    pub fn replay_ahead(&self) -> Replay {
        let current = &self.history.current;
        self.recipe((&current.log, &current.scenes))
    }

    fn recipe(&self, (changes, scenes): (&[LoggedChange], &[SceneMark])) -> Replay {
        let History {
            beginning, current, ..
        } = &self.history;
        let settings = settings::portable(&beginning.controls);
        Replay::new(beginning.seed, current.end, scenes, settings, changes)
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
        let changes = branch.changes_after(target.min(self.time()));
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
            SeekChoice::KeepCurrent => origin.settings.clone().elsewhere(),
            SeekChoice::RestoreEarlier => late.earlier,
        };
        self.settle(settings.after(late.touched));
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
        let (from, settings) = (self.time(), self.settings());
        let old = mem::replace(&mut self.engine, engine);
        if !dropped {
            self.fade = Some(Fade::new(Some(Box::new(old)), seek.fade));
        }
        self.history.go_to(seek.place, from, settings.clone());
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

        let earlier = self.settings();
        match seek.choice {
            Some(SeekChoice::KeepCurrent) => {
                self.settle(settings.elsewhere());
            }
            Some(SeekChoice::RestoreEarlier) => {
                self.settle(earlier.after(seek.touched));
            }
            Some(SeekChoice::ReplayChanges) | None => {
                if seek.unasked
                    && let Some(origin) = &mut self.history.origin
                {
                    origin.late = Some(Late {
                        earlier,
                        touched: Vec::new(),
                    });
                }
                for action in seek.touched {
                    self.carry_out(action);
                }
            }
        }
        self.catch_up();
    }

    /// Does something now. Logged changes of other things are still replayed, except after a
    /// change of the scene, which sets everything.
    fn carry_out(&mut self, action: Action) {
        let origin = self.history.origin.as_mut();
        if let Some(late) = origin.and_then(|origin| origin.late.as_mut()) {
            late.touched.push(action.clone());
        }
        match action {
            Action::Control(change) => self.set(change.into()),
            Action::Course(course) => self.set(Change::Course(course)),
            Action::Scene(settings) => self.change_scene(settings),
        }
    }

    fn set(&mut self, change: Change) {
        self.depart();
        let time = self.time();
        self.history.current.set(time, change);
        self.plan.invalidate();
    }

    /// Changes everything to these settings at once and replays nothing more.
    fn settle(&mut self, settings: Settings) {
        self.depart();
        let time = self.time();
        self.history.current.clear_from(time, |_| false);
        let changes = settings::changes(self.steering().set(), &settings.set, Change::Set);
        let is_other_scene = self.history.current.scene_at(time) != settings.scene.as_deref();
        self.enter(changes, is_other_scene, settings.scene);
    }

    /// Glides to these settings and replays nothing more.
    fn change_scene(&mut self, settings: Settings) {
        self.depart();
        // While playback is paused, a scene change can replace another one that has not begun. What
        // the listener has set besides stays, in case this one is cancelled.
        let keeps = |change: &Change| !matches!(change, Change::Glide(_));
        self.history.current.clear_from(self.time(), keeps);
        let changes = settings::changes(self.steering().set(), &settings.set, Change::Glide);
        // A scene can also change to itself, after the listener has changed some of its controls.
        let begins = !changes.is_empty()
            || self.history.current.scene_at(self.time()) != settings.scene.as_deref();
        self.enter(changes, begins, settings.scene);
    }

    /// Logs changes for the next block, and the scene if it begins with them. Nothing is logged for
    /// a later one.
    fn enter(&mut self, changes: Vec<Change>, begins: bool, scene: Option<String>) {
        let time = self.time();
        let branch = &mut self.history.current;
        let changes = changes.into_iter();
        branch
            .log
            .extend(changes.map(|change| LoggedChange { time, change }));
        if begins {
            branch.scenes.push(SceneMark { time, name: scene });
        }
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

    /// Whether the page should hear of a temperature. Small steps wait for the next full second.
    fn is_news(&self, temperature: Temperature) -> bool {
        /// In thousandths.
        const STEP: u16 = 10;
        self.shown.temperature.is_none_or(|shown| {
            let [before, now] = [shown, temperature].map(|reading| reading.now.thousandths());
            shown.holds_until != temperature.holds_until
                || before.abs_diff(now) >= STEP
                || before != now && self.time().0.is_multiple_of(SECOND)
        })
    }

    /// Tells the page what is different from what it was told last.
    fn tell(&mut self) {
        let steering = self.steering();
        let controls = steering.set().controls;
        let changes = settings::between(&self.shown.controls, &controls);
        if !changes.is_empty() {
            self.shown.controls = controls;
            self.updates.push(Update::Controls(changes));
        }
        let scene = SceneState {
            name: self.settings_of(steering.set()).scene,
            changing: steering.before_scene_change().is_some(),
        };
        if self.shown.scene.as_ref() != Some(&scene) {
            self.shown.scene = Some(scene.clone());
            self.updates.push(Update::Scene(scene));
        }
        let temperature = steering.temperature(self.time());
        if self.is_news(temperature) {
            self.shown.temperature = Some(temperature);
            self.updates.push(Update::Temperature(temperature));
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

/// The controls of a scene that the listener asks for.
fn scene_controls(name: &str, own: Option<Vec<ControlChange>>) -> Result<Controls, CommandError> {
    let Some(changes) = own else {
        let scene = Scene::named(name).ok_or(CommandError::UnknownScene)?;
        return Ok(scene.controls());
    };
    let mut controls = Scene::Everyday.controls();
    for change in changes {
        controls.apply(change)?;
    }
    Ok(controls)
}
