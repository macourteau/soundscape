use soundscape_engine::{
    Composition, audio::SAMPLE_RATE, echo::LongEcho, event::Event, time::SampleTime,
};
use soundscape_sound::{Performer, Quality};

use crate::{
    branch::{Branch, follow},
    message::LoggedChange,
    playback::{Playback, written_at},
};

const SECOND: u64 = SAMPLE_RATE as u64;

/// How long the music plays silently, at least, before it is heard. By then nearly everything
/// sounds as it did; only long held notes swell in their own way.
const LEAD: u64 = 10 * SECOND;

/// The same while the long echo repeats a phrase. Its last repeat comes up to 32 seconds after the
/// note, which has to be played for it.
pub(crate) const LONGEST_LEAD: u64 = 40 * SECOND;

/// Playback on its way to a moment of the history.
///
/// It begins some time before that moment, from the music alone, and plays silently up to it. The
/// session carries out one small step at a time, so that live playback can go first.
#[derive(Debug)]
pub struct Approach {
    /// The music where it sets out.
    from: Composition,
    target: SampleTime,
    log: Vec<LoggedChange>,
    playback: Playback,
    quality: Quality,
}

/// The end of an [`Approach`], from which an export goes on.
#[derive(Debug)]
pub struct Arrival {
    /// What has played up to that moment. None if nothing comes before it.
    pub performer: Option<Performer>,
    /// The music at that moment. That of the performer is ahead of its sound.
    pub music: Composition,
    /// The control changes that follow from there on.
    pub changes: Vec<LoggedChange>,
}

impl Approach {
    /// Sets out to a moment that the branch [reaches](Branch::start).
    pub(crate) fn new(branch: &Branch, target: SampleTime, quality: Quality) -> Self {
        // A phrase that begins between this moment and the target needs no more than the usual lead,
        // which begins even earlier.
        let is_repeating = repeats(branch.music_before(target));
        let lead = if is_repeating { LONGEST_LEAD } else { LEAD };
        let start = SampleTime(target.0.saturating_sub(lead));
        let from = branch.music_before(start).clone();
        Self::from(from, branch, target, quality)
    }

    /// The same without anything that sounds there already.
    pub(crate) fn from_silence(branch: &Branch, target: SampleTime, quality: Quality) -> Self {
        let mut music = branch.music_before(target).clone();
        write_up_to(target, &mut music, &branch.log);
        Self::from(music, branch, target, quality)
    }

    fn from(from: Composition, branch: &Branch, target: SampleTime, quality: Quality) -> Self {
        Self {
            playback: Playback::Ready(from.clone().into()),
            from,
            target,
            log: branch.log.clone(),
            quality,
        }
    }

    /// Plays the next block silently, unless it has arrived.
    pub fn step(&mut self) {
        if !self.has_arrived() {
            self.playback.play(&self.log, self.quality);
        }
    }

    /// Whether it is at the moment it goes to.
    #[must_use]
    pub fn has_arrived(&self) -> bool {
        self.playback.time() >= self.target
    }

    /// The moment it goes to, the start of a block.
    #[must_use]
    pub const fn target(&self) -> SampleTime {
        self.target
    }

    /// How much of the way is done, in percent.
    pub(crate) fn percent(&self) -> u8 {
        let from = self.from.time();
        let (done, whole) = (self.playback.time() - from, self.target - from);
        (done * 100).checked_div(whole).unwrap_or(100) as u8
    }

    /// The music as far as it is written on arrival.
    pub(crate) fn written(&self) -> Composition {
        self.music_at(written_at(self.target))
    }

    /// The music at a moment that is not before the one where it sets out.
    fn music_at(&self, time: SampleTime) -> Composition {
        let mut music = self.from.clone();
        write_up_to(time, &mut music, &self.log);
        music
    }

    /// Goes whatever is left of the way at once.
    pub(crate) fn arrive(mut self) -> Playback {
        while !self.has_arrived() {
            self.step();
        }
        self.playback
    }

    /// The same for an export.
    #[must_use]
    pub fn finish(self) -> Arrival {
        let music = self.music_at(self.target);
        let changes = self.log.iter().filter(|logged| logged.time >= self.target);
        let changes = changes.copied().collect();
        let performer = match self.arrive() {
            Playback::Ready(_) => None,
            Playback::Playing(performer) => Some(*performer),
        };
        Arrival {
            performer,
            music,
            changes,
        }
    }
}

/// Writes the music up to a moment, with its changes. Nothing plays it.
fn write_up_to(time: SampleTime, music: &mut Composition, log: &[LoggedChange]) {
    while music.time() < time {
        follow(log, music);
        music.write();
    }
}

/// Whether the long echo still has something to repeat.
fn repeats(music: &Composition) -> bool {
    let in_force = music.playing().events(music.time());
    let opens = |event| matches!(event, Event::LongEcho(LongEcho::Opens { .. }));
    in_force.into_iter().any(|timed| opens(timed.event))
}
