use std::mem;

use serde::Serialize;
use soundscape_engine::{
    Composition,
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    element::Element,
    scenes::{
        Change, ControlChange, Controls, Course, Moment, Scene, Setting, Steering, Temperature,
    },
    time::SampleTime,
};
use soundscape_sound::Quality;

use crate::{
    approach::Approach,
    branch::changes_at,
    fade::Fade,
    history::{Beginning, History, Late, OpenError, Place, SAVE_EVERY, SNAPSHOT_EVERY, Save},
    message::{
        Command, CommandError, Levels, LoggedChange, Offer, Reach, SceneMark, SceneState,
        SeekChoice, SeekProgress, Update,
    },
    plan::Plan,
    playback::{Playback, written_at},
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
    /// Its music has not been given the changes logged for its next block yet.
    playback: Playback,
    history: History,
    /// An opened timeline, until it is ready to be heard.
    opening: Option<Opening>,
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

/// The sound of an opened timeline on its way to where that goes on.
#[derive(Debug)]
struct Opening {
    approach: Approach,
    /// The music as far as it will be written then. What the listener does before applies from there.
    music: Composition,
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
    /// Playback has moved while it was paused, or an opened timeline is ready to be played. Audio
    /// that has not been heard yet must be dropped.
    Moved,
}

impl Session {
    /// A new timeline with these controls, in the scene of this name if it is known. `saving` says
    /// whether the host has a place for [saves](Self::take_saves).
    #[must_use]
    pub fn new(seed: u32, controls: Controls, scene: Option<String>, saving: bool) -> Self {
        let history = History::new(Beginning { seed, controls }, scene);
        let playback = Playback::Ready(Composition::new(seed, controls).into());
        let mut session = Self::with(playback, history, saving);
        session.keep_history();
        session.tell();
        session
    }

    /// Continues a timeline from the history that the same build saved.
    ///
    /// Its sound has to be prepared, as for a seek. [`work`](Self::work) does that and says when
    /// playback can begin. A block that is asked for earlier takes as long as the rest of it.
    ///
    /// # Errors
    ///
    /// When the history is damaged.
    pub fn open(history: &[u8]) -> Result<Self, OpenError> {
        let (history, position) = History::read(history)?;
        let approach = Approach::new(&history.current, position, Quality::Live);
        let music = approach.written();
        // It plays nothing, but knows the music at this moment.
        let silent = Playback::Ready(history.current.music_before(position).clone().into());
        let mut session = Self::with(silent, history, true);
        session.opening = Some(Opening { approach, music });
        session.tell();
        Ok(session)
    }

    fn with(playback: Playback, history: History, saving: bool) -> Self {
        let time = playback.time();
        let controls = playback.music().steering().set().controls;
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
            playback,
            history,
            opening: None,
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
        self.playback.time()
    }

    /// The music, before the changes that take effect with its next block. It is a block ahead of
    /// what is [played](Self::time), except at the beginning.
    #[must_use]
    pub const fn composition(&self) -> &Composition {
        match &self.opening {
            Some(opening) => &opening.music,
            None => self.playback.music(),
        }
    }

    /// The moment from which the music follows what the listener does.
    const fn next_change(&self) -> SampleTime {
        self.composition().time()
    }

    /// The steering of the music, with the changes that take effect with its next block.
    fn steering(&self) -> Steering {
        let time = self.next_change();
        let mut steering = self.composition().steering().clone();
        for logged in changes_at(&self.history.current.log, time) {
            let applied = steering.apply(logged.change, time);
            applied.expect("only valid changes are logged");
        }
        steering
    }

    /// The settings for the next block of the music.
    fn settings(&self) -> Settings {
        self.settings_of(self.steering().set())
    }

    fn settings_of(&self, set: &Setting) -> Settings {
        let scene = self.history.current.scene_at(self.next_change());
        Settings {
            set: *set,
            scene: scene.map(str::to_owned),
        }
    }

    /// Carries out a command. A control change takes effect in the next block of the
    /// [music](Self::composition).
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
                let scene = self.history.current.scene_before(self.next_change());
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
        let moment = self.composition().moment().ok_or(CommandError::NotBegun)?;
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
        self.begin_opened();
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
        self.playback.play(&self.history.current.log, Quality::Live);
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
                if !fade.mix(self.playback.output(), &mut self.output) {
                    self.fade = None;
                }
            }
            None => self.output.clone_from(self.playback.output()),
        }
        self.tell();
        &self.output
    }

    /// Adds the block that was just played to the recorded timeline.
    fn record(&mut self, time: SampleTime) {
        let branch = &mut self.history.current;
        branch.end = self.playback.time();
        let events = self.playback.events();
        branch.events.extend_from_slice(events);
        let events = events.iter().copied();
        self.updates.extend(events.map(Update::Event));
        if time.0.is_multiple_of(SECOND) {
            let level = |element| (self.playback.music().level(element) * 1000.0).round() as u16;
            let levels = Levels {
                time,
                levels: Element::ALL.map(level),
            };
            branch.levels.push(levels);
            self.updates.push(Update::Levels(levels));
        }
    }

    fn keep_history(&mut self) {
        let music = self.playback.music();
        let kept = self.history.current.snapshots.last();
        let is_new = kept.is_none_or(|last| last.time() < music.time());
        if is_new && music.time().0.is_multiple_of(SNAPSHOT_EVERY) {
            let target = self.seek.as_ref().map(|seek| seek.approach.target());
            self.history.keep(music.clone(), target);
        }
        let time = self.time();
        if self.saving && time.0.is_multiple_of(SAVE_EVERY) {
            let settings = settings::portable(&self.settings().set.controls);
            self.saves.push(self.history.save(time, settings));
        }
    }

    /// Does a small part of what can wait. That is well under a millisecond of work, except when a
    /// seek begins to play or the notes ahead are planned, which take a few.
    pub fn work(&mut self) -> Work {
        let work = self.next_step();
        self.tell();
        work
    }

    /// Whether [`work`](Self::work) has something to do.
    #[must_use]
    pub fn has_work(&self) -> bool {
        let seeks =
            |seek: &Seek| !seek.approach.has_arrived() || (self.paused && seek.choice.is_some());
        !self.plan.is_valid() || self.opening.is_some() || self.seek.as_ref().is_some_and(seeks)
    }

    fn next_step(&mut self) -> Work {
        if !self.plan.is_valid() {
            self.renew_plan();
            return Work::More;
        }
        if let Some(opening) = &mut self.opening {
            if !opening.approach.has_arrived() {
                opening.approach.step();
                return Work::More;
            }
            self.begin_opened();
            return Work::Moved;
        }
        let Some(seek) = &mut self.seek else {
            return Work::Done;
        };
        if !seek.approach.has_arrived() {
            seek.approach.step();
            return Work::More;
        }
        if self.paused && seek.choice.is_some() {
            // Nobody hears the fade that may be going on.
            self.fade = None;
            self.move_playback(true);
            return Work::Moved;
        }
        Work::Done
    }

    /// Lets an opened timeline be heard, if it is not yet.
    fn begin_opened(&mut self) {
        if let Some(opening) = self.opening.take() {
            self.playback = opening.approach.arrive();
            // The sound was in full swing.
            self.fade = Some(Fade::new(None, LONG_FADE));
        }
    }

    fn renew_plan(&mut self) {
        let branch = &self.history.current;
        let news = self.plan.renew(&self.playback, &branch.log, branch.end);
        self.updates.extend(news);
    }

    /// Tells the session that nothing more can be saved.
    pub fn stop_saving(&mut self) {
        self.saving = false;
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

    /// Prepares the sound at a moment of the timeline as shown, for an export.
    #[must_use]
    pub fn approach(&self, time: SampleTime) -> Approach {
        Approach::new(&self.history.current, self.reachable(time), Quality::File)
    }

    /// The same for an export that begins in silence.
    #[must_use]
    pub fn approach_from_silence(&self, time: SampleTime) -> Approach {
        Approach::from_silence(&self.history.current, self.reachable(time), Quality::File)
    }

    /// What went wrong in the sound since somebody asked last, in words for a developer. Without a
    /// mistake in the program nothing does.
    #[must_use = "it is told only once"]
    pub fn take_faults(&mut self) -> Vec<String> {
        self.playback.take_faults()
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
        let changes = branch.changes_after(written_at(target.min(self.time())));
        self.seek = Some(Seek {
            place: Place::Current,
            approach: Approach::new(branch, target, Quality::Live),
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
            approach: Approach::new(branch, origin.time, Quality::Live),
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
    /// than two moments are heard at once.
    fn can_move(&self) -> bool {
        let ready = |seek: &Seek| seek.choice.is_some() && seek.approach.has_arrived();
        self.fade.is_none() && self.seek.as_ref().is_some_and(ready)
    }

    /// Continues playback at the target of the seek.
    fn move_playback(&mut self, dropped: bool) {
        let Some(seek) = self.seek.take() else {
            return;
        };
        let playback = seek.approach.arrive();
        if !self.plan.is_valid() {
            // The page goes on showing what comes after the recorded timeline.
            self.renew_plan();
        }
        let (from, settings) = (self.time(), self.settings());
        let old = mem::replace(&mut self.playback, playback);
        if !dropped {
            self.fade = Some(Fade::new(Some(old), seek.fade));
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
        let time = self.next_change();
        self.history.current.set(time, change);
        self.follow_log();
    }

    /// Takes up what was logged for the next block of the music.
    fn follow_log(&mut self) {
        self.plan.invalidate();
        // On its way, a seek has that block written with the log of before if it goes there.
        let time = self.next_change();
        if let Some(seek) = &mut self.seek
            && seek.place == Place::Current
            && seek.approach.target() == time
        {
            seek.approach = Approach::new(&self.history.current, time, Quality::Live);
        }
    }

    /// Changes everything to these settings at once and replays nothing more.
    fn settle(&mut self, settings: Settings) {
        self.depart();
        let time = self.next_change();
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
        let time = self.next_change();
        self.history.current.clear_from(time, keeps);
        let changes = settings::changes(self.steering().set(), &settings.set, Change::Glide);
        // A scene can also change to itself, after the listener has changed some of its controls.
        let begins =
            !changes.is_empty() || self.history.current.scene_at(time) != settings.scene.as_deref();
        self.enter(changes, begins, settings.scene);
    }

    /// Logs changes for the next block of the music, and the scene if it begins with them. Nothing
    /// is logged for a later one.
    fn enter(&mut self, changes: Vec<Change>, begins: bool, scene: Option<String>) {
        let time = self.next_change();
        let branch = &mut self.history.current;
        let changes = changes.into_iter();
        branch
            .log
            .extend(changes.map(|change| LoggedChange { time, change }));
        if begins {
            branch.scenes.push(SceneMark { time, name: scene });
        }
        self.follow_log();
    }

    /// Starts a branch here, if this is on the recorded timeline.
    fn depart(&mut self) {
        let time = self.next_change();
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
                || before != now && self.next_change().0.is_multiple_of(SECOND)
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
        let temperature = steering.temperature(self.next_change());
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
