use soundscape_engine::{
    Composition,
    audio::{BLOCK, Rate, StereoBlock},
    event::TimedEvent,
    time::SampleTime,
};
use soundscape_sound::{Performer, Quality};

use crate::{
    branch::{follow, play},
    message::LoggedChange,
};

/// Music that is played, or is about to be.
///
/// Once it plays, the music is written one block ahead of the sound. Whatever the listener changes
/// applies from [there](Self::music) on.
#[derive(Debug)]
pub(crate) enum Playback {
    /// Nothing is written of what comes, so that even the first note follows what the listener sets
    /// before it.
    Ready(Box<Composition>),
    Playing(Box<Performer>),
}

impl Playback {
    /// Time of the first sample of the next block of sound.
    pub(crate) const fn time(&self) -> SampleTime {
        match self {
            Self::Ready(music) => music.time(),
            Self::Playing(performer) => performer.time(),
        }
    }

    /// The music, before the changes logged for its next block.
    pub(crate) const fn music(&self) -> &Composition {
        match self {
            Self::Ready(music) => music,
            Self::Playing(performer) => performer.composition(),
        }
    }

    /// Plays the next block, with the changes of the log.
    pub(crate) fn play(&mut self, log: &[LoggedChange], quality: Quality) -> &StereoBlock {
        if let Self::Ready(music) = self {
            let music = Composition::clone(music);
            let direct = |music: &mut Composition| follow(log, music);
            let performer = Performer::resume(music, Rate::CLOCK, quality, direct);
            *self = Self::Playing(Box::new(performer));
        }
        if let Self::Playing(performer) = self {
            play(&mut **performer, log);
        }
        self.output()
    }

    /// The block played last.
    pub(crate) fn output(&self) -> &StereoBlock {
        match self {
            Self::Ready(_) => &StereoBlock::SILENCE,
            Self::Playing(performer) => performer.output(),
        }
    }

    /// The events of the block played last.
    pub(crate) fn events(&self) -> &[TimedEvent] {
        match self {
            Self::Ready(_) => &[],
            Self::Playing(performer) => performer.events(),
        }
    }

    /// The events that are written and not heard yet.
    pub(crate) fn coming(&self) -> impl Iterator<Item = &TimedEvent> {
        let performer = match self {
            Self::Ready(_) => None,
            Self::Playing(performer) => Some(performer),
        };
        performer
            .into_iter()
            .flat_map(|performer| performer.coming())
    }

    /// What went wrong since somebody asked last, in words for a developer.
    pub(crate) fn take_faults(&mut self) -> Vec<String> {
        match self {
            Self::Ready(_) => Vec::new(),
            Self::Playing(performer) => performer.take_faults(),
        }
    }
}

/// How far the music is written once the sound is at a moment. Nothing is written before the
/// beginning, where playback is [ready](Playback::Ready).
pub(crate) const fn written_at(time: SampleTime) -> SampleTime {
    match time.0 {
        0 => time,
        time => SampleTime(time + BLOCK as u64),
    }
}
