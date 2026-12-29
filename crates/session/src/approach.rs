use soundscape_engine::{
    Composition, Engine,
    audio::{Rate, SAMPLE_RATE},
    echo::LongEcho,
    event::Event,
    time::SampleTime,
};

use crate::{
    branch::{Branch, play},
    message::LoggedChange,
};

const SECOND: u64 = SAMPLE_RATE as u64;

/// How long an engine plays silently, at least, before it is heard. By then nearly everything
/// sounds as it did; only long held notes swell in their own way.
const LEAD: u64 = 10 * SECOND;

/// The same while the long echo repeats a phrase. Its last repeat comes up to 32 seconds after the
/// note, which has to be played for it.
pub(crate) const LONGEST_LEAD: u64 = 40 * SECOND;

/// An engine on its way to a moment of the history.
///
/// It begins some time before that moment, from the music alone, and plays silently up to it. The
/// session carries out one small step at a time, so that live playback can go first.
#[derive(Debug)]
pub struct Approach {
    from: SampleTime,
    target: SampleTime,
    log: Vec<LoggedChange>,
    engine: Box<Engine>,
}

impl Approach {
    /// Sets out to a moment that the branch [reaches](Branch::start).
    pub(crate) fn new(branch: &Branch, target: SampleTime) -> Self {
        // A phrase that begins between this moment and the target needs no more than the usual lead,
        // which begins even earlier.
        let is_repeating = repeats(branch.music_before(target));
        let lead = if is_repeating { LONGEST_LEAD } else { LEAD };
        let start = SampleTime(target.0.saturating_sub(lead));
        let engine = Engine::resume(branch.music_before(start).clone(), Rate::CLOCK);
        Self {
            from: engine.time(),
            target,
            log: branch.log.clone(),
            engine: Box::new(engine),
        }
    }

    /// Plays the next block silently, unless the engine has arrived.
    pub fn step(&mut self) {
        if !self.has_arrived() {
            play(&mut *self.engine, &self.log);
        }
    }

    /// Whether the engine is at the moment it goes to.
    #[must_use]
    pub fn has_arrived(&self) -> bool {
        self.engine.time() >= self.target
    }

    /// The moment it goes to, the start of a block.
    #[must_use]
    pub const fn target(&self) -> SampleTime {
        self.target
    }

    /// How much of the way is done, in percent.
    pub(crate) fn percent(&self) -> u8 {
        let (done, whole) = (self.engine.time() - self.from, self.target - self.from);
        (done * 100).checked_div(whole).unwrap_or(100) as u8
    }

    /// Goes whatever is left of the way at once. Returns the engine and the control changes that
    /// follow from there on.
    #[must_use]
    pub fn finish(mut self) -> (Engine, Vec<LoggedChange>) {
        while !self.has_arrived() {
            self.step();
        }
        self.log.retain(|logged| logged.time >= self.target);
        (*self.engine, self.log)
    }
}

/// Whether the long echo still has something to repeat.
fn repeats(music: &Composition) -> bool {
    let in_force = music.playing().events(music.time());
    let opens = |event| matches!(event, Event::LongEcho(LongEcho::Opens { .. }));
    in_force.into_iter().any(|timed| opens(timed.event))
}
