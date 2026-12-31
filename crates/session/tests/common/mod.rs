//! A host with a clock and time slices that the test controls, and a performer to compare with.

#![allow(dead_code, reason = "each test file uses a part of it")]

use soundscape_engine::{
    Composition,
    audio::{BLOCK, Rate, SAMPLE_RATE, StereoBlock},
    element::Element,
    event::{Event, TimedEvent},
    scenes::{Amount, Change, ControlChange, Controls, LevelRange, Scene},
    time::{SampleTime, Tempo},
};
use soundscape_session::{Command, LoggedChange, Save, SeekChoice, Session, Update, Work};
use soundscape_sound::{Performer, Quality};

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

/// The moment from which the music follows what the listener does when playback is at this second.
/// The block that is heard next is written already, except at the beginning.
pub(crate) fn set_at(second: u64) -> SampleTime {
    let written = if second == 0 { 0 } else { BLOCK as u64 };
    seconds(second) + written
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

/// Plays a session as a host does.
pub(crate) struct Host {
    pub session: Session,
    /// What was saved last.
    pub saved: Option<Save>,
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
            saved: None,
            updates: Vec::new(),
        };
        host.tell(Command::SetPaused(false));
        host
    }

    /// Opens what was saved last, as after the page was closed.
    pub(crate) fn reopen(&self) -> Self {
        let save = self.saved.as_ref().expect("a save");
        Self::of(Session::open(&save.history).expect("a readable save"))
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
        self.collect();
        work
    }

    fn collect(&mut self) {
        if let Some(save) = self.session.take_saves().pop() {
            self.saved = Some(save);
        }
        self.updates.extend(self.session.take_updates());
    }

    /// The last update that `pick` accepts.
    pub(crate) fn last<T>(&self, pick: impl Fn(&Update) -> Option<T>) -> T {
        self.updates.iter().rev().find_map(pick).expect("an update")
    }

    /// The events that the page should expect now, put together from what it was told.
    fn planned(&self) -> Vec<TimedEvent> {
        let mut plan: Vec<TimedEvent> = Vec::new();
        for update in &self.updates {
            match update {
                Update::Planned { from, events } => {
                    plan.retain(|timed| timed.time < *from);
                    plan.extend(events);
                }
                Update::Cut(time) => plan.retain(|timed| timed.time < *time),
                Update::Timeline(_) => plan.clear(),
                _ => {}
            }
        }
        plan.retain(|timed| timed.time >= self.session.time());
        plan
    }

    /// Checks that what was planned is what happens in the next 15 seconds.
    pub(crate) fn assert_goes_as_planned(&mut self) {
        self.work();
        let plan = self.planned();
        let is_note = |timed: &TimedEvent| matches!(timed.event, Event::NoteOn(_));
        assert!(plan.iter().any(is_note));
        self.updates.clear();
        self.play(15);
        let played = self.updates.iter().filter_map(|update| match update {
            Update::Event(event) => Some(*event),
            _ => None,
        });
        assert_eq!(played.collect::<Vec<_>>(), plan);
    }

    /// Checks that playback goes on exactly like a performer that was given these changes at these
    /// moments. After a seek it does so if the sound was prepared from the beginning of the
    /// timeline, which it is up to 20 seconds.
    ///
    /// No other change may be logged either, neither one that is still to come nor one that takes
    /// longer to be heard.
    pub(crate) fn assert_sounds_like(
        &mut self,
        controls: Controls,
        changes: &[(SampleTime, impl Into<Change> + Copy)],
        for_seconds: usize,
    ) {
        let now = self.session.time();
        let mut performer = performer_at(controls, changes, now);
        for (index, heard) in self.play(for_seconds).iter().enumerate() {
            let expected = play_block(&mut performer, changes);
            assert_eq!(*heard, expected.0, "block {index} after {now:?}");
        }
        self.assert_logged(changes);
    }

    /// The same for a sound that was prepared from a later moment: the music is exactly the same,
    /// and every part of it is about as loud.
    pub(crate) fn assert_plays_like(
        &mut self,
        controls: Controls,
        changes: &[(SampleTime, impl Into<Change> + Copy)],
        for_seconds: usize,
    ) {
        let now = self.session.time();
        let mut performer = performer_at(controls, changes, now);
        let mut powers = [0.0; 2];
        for second in 0..for_seconds {
            let music = [self.session.composition(), performer.composition()].map(stored);
            assert!(music[0] == music[1], "music {second} s after {now:?}");
            let expected = (0..SECOND).map(|_| play_block(&mut performer, changes).0);
            powers[0] += power(&self.play(1));
            powers[1] += power(&expected.collect::<Vec<_>>());
        }
        let difference = 10.0 * (powers[0] / powers[1]).log10();
        println!("{difference:+.2} dB in {for_seconds} s after {now:?}");
        // The drone began again, and swells in its own way.
        assert!(difference.abs() < 1.5, "{difference} dB");
        self.assert_logged(changes);
    }

    /// Checks that the music is the one that its log leads to, which is how files and later seeks
    /// compute it again.
    pub(crate) fn assert_follows_its_log(&self) {
        let recipe = self.session.replay_ahead();
        let changes: Vec<_> = recipe.changes.iter().map(|l| (l.time, l.change)).collect();
        let music = self.session.composition();
        let again = music_at(sparse(), &changes, music.time());
        assert!(stored(&again) == stored(music), "{changes:?}");
    }

    fn assert_logged(&self, changes: &[(SampleTime, impl Into<Change> + Copy)]) {
        let logged = self.session.replay_ahead().changes;
        let is_logged = |&(time, change): &(SampleTime, _)| {
            let change = Into::into(change);
            logged.contains(&LoggedChange { time, change })
        };
        assert!(
            logged.len() == changes.len() && changes.iter().all(is_logged),
            "{logged:?}"
        );
    }
}

/// The whole state of the music, to compare it.
pub(crate) fn stored(music: &Composition) -> Vec<u8> {
    postcard::to_allocvec(music).expect("music can be stored")
}

pub(crate) fn power(blocks: &[StereoBlock]) -> f64 {
    let samples = blocks.iter().flat_map(|b| b.left.iter().chain(&b.right));
    samples.map(|&sample| f64::from(sample).powi(2)).sum()
}

/// Applies the changes for the next block of the music.
fn direct(music: &mut Composition, changes: &[(SampleTime, impl Into<Change> + Copy)]) {
    let now = music.time();
    for (_, change) in changes.iter().filter(|(time, _)| *time == now) {
        music.apply(*change).expect("a valid change");
    }
}

/// Plays one block with the changes for its moment.
pub(crate) fn play_block(
    performer: &mut Performer,
    changes: &[(SampleTime, impl Into<Change> + Copy)],
) -> (StereoBlock, Vec<TimedEvent>) {
    performer.render_with(|music| direct(music, changes));
    (performer.output().clone(), performer.events().to_vec())
}

/// The music at this moment, before the changes for it.
pub(crate) fn music_at(
    controls: Controls,
    changes: &[(SampleTime, impl Into<Change> + Copy)],
    time: SampleTime,
) -> Composition {
    let mut music = Composition::new(SEED, controls);
    while music.time() < time {
        direct(&mut music, changes);
        music.write();
    }
    music
}

/// What plays this music from here on.
pub(crate) fn performer_of(
    music: Composition,
    changes: &[(SampleTime, impl Into<Change> + Copy)],
    quality: Quality,
) -> Performer {
    Performer::resume(music, Rate::CLOCK, quality, |music| direct(music, changes))
}

/// The same after it has played up to a moment.
pub(crate) fn play_until(
    mut performer: Performer,
    changes: &[(SampleTime, impl Into<Change> + Copy)],
    time: SampleTime,
) -> Performer {
    while performer.time() < time {
        play_block(&mut performer, changes);
    }
    performer
}

/// A performer that was driven directly from the start to this moment.
pub(crate) fn performer_at(
    controls: Controls,
    changes: &[(SampleTime, impl Into<Change> + Copy)],
    time: SampleTime,
) -> Performer {
    let beginning = Composition::new(SEED, controls);
    let performer = performer_of(beginning, changes, Quality::Live);
    play_until(performer, changes, time)
}
