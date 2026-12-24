//! Playing one note after the other, from a rhythm that is planned ahead.

use serde::{Deserialize, Serialize};

use super::stage::{Held, Stage};
use crate::{
    element::Element, event::Velocity, harmony::Pitch, instruments::Drum, time::SampleTime,
    transport::Transport,
};

/// The unit of note values: a twelfth of a beat, which divides eighths and triplets alike.
pub(super) const TICK: u64 = Transport::BEAT / 12;

/// The most notes in a figure.
pub(super) const LONGEST_FIGURE: usize = 8;

/// A few notes that belong together, in order.
pub(super) type Figure = [Option<Planned>; LONGEST_FIGURE];

/// A note with its time. Its pitch is chosen when it starts, from the harmony at that moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Planned {
    /// Position in units of [`BEAT`](Transport::BEAT), like the end.
    pub(super) start: u64,
    pub(super) end: u64,
    pub(super) velocity: Velocity,
    pub(super) tone: Tone,
}

/// Which pitch a note takes, mostly from the harmony.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) enum Tone {
    /// The root of the chord.
    Root,
    /// Its fifth, or the root if the chord has no fifth.
    Fifth,
    /// The root, an octave higher.
    Octave,
    /// Another note of the chord.
    Color,
    /// Anywhere in the range of the element, from 0 at the bottom to 255 at the top.
    Anywhere(u8),
    /// This many notes of the chord above the note before.
    Steps(i8),
    /// The note of a drum, whatever the harmony.
    Drum(Drum),
}

/// What is known about a note when its pitch is chosen.
#[derive(Debug, Clone, Copy)]
pub(super) struct Moment {
    pub(super) start: SampleTime,
    pub(super) end: SampleTime,
    pub(super) tone: Tone,
    /// The note before in the line.
    pub(super) previous: Option<Pitch>,
}

/// An element that plays one note at a time.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Line {
    figure: Figure,
    sounding: Option<Sounding>,
    previous: Option<Pitch>,
    /// Position at which the last note was to start.
    last_start: Option<u64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Sounding {
    note: Held,
    /// Position at which it is released.
    end: u64,
}

impl Line {
    /// Plays these notes from now on. A note that is sounding goes on until the first of them.
    pub(super) const fn set(&mut self, figure: Figure) {
        self.figure = figure;
    }

    /// Position at which the last note was to start.
    pub(super) const fn last_start(&self) -> Option<u64> {
        self.last_start
    }

    /// When the first note of the figure starts, if that is in the block that starts now.
    pub(super) fn begins(&self, now: Transport) -> Option<SampleTime> {
        let first = self.figure[0].filter(|note| note.end > now.position())?;
        now.due(first.start)
    }

    /// Every note that is still to come, as it would be if nothing changed until then. `pitch`
    /// chooses the pitches, as in [`play`](Self::play).
    pub(super) fn foresee<'a>(
        &self,
        stage: &'a Stage<'_>,
        pitch: impl Fn(&Stage<'_>, Moment) -> Option<Pitch> + 'a,
    ) -> impl Iterator<Item = Option<(Moment, Pitch)>> + 'a {
        let mut previous = self.previous;
        self.figure.into_iter().map(move |planned| {
            let note = planned?;
            let time_of = |position| stage.now.time_of(position, stage.controls.tempo());
            let moment = Moment {
                start: time_of(note.start),
                end: time_of(note.end),
                tone: note.tone,
                previous,
            };
            let pitch = pitch(stage, moment)?;
            previous = Some(pitch);
            Some((moment, pitch))
        })
    }

    /// Plays the notes of one block. `pitch` chooses their pitches; where it finds none, the line
    /// rests.
    pub(super) fn play(
        &mut self,
        stage: &mut Stage<'_>,
        element: Element,
        mut pitch: impl FnMut(&Stage<'_>, Moment) -> Option<Pitch>,
    ) {
        self.finish(stage, element);
        let now = stage.now;
        for planned in &mut self.figure {
            let Some(note) = *planned else { continue };
            if note.end <= now.position() {
                *planned = None;
                continue;
            }
            // An element that is off leaves its notes planned, so that switching it on in the
            // middle of a note is heard at once.
            if !stage.plays(element) {
                continue;
            }
            let Some(start) = now.due(note.start) else {
                continue;
            };
            *planned = None;
            let moment = Moment {
                start,
                end: now.time_of(note.end, stage.controls.tempo()),
                tone: note.tone,
                previous: self.previous,
            };
            let Some(pitch) = pitch(stage, moment) else {
                continue;
            };
            if let Some(before) = self.sounding.take() {
                stage.release(start, element, before.note);
            }
            self.previous = Some(pitch);
            self.last_start = Some(note.start);
            self.sounding = stage
                .start(start, element, pitch, note.velocity)
                .map(|held| Sounding {
                    note: held,
                    end: note.end,
                });
        }
    }

    /// Releases the sounding note when it ends, when a chord comes that it does not fit, or when
    /// the element is switched off.
    fn finish(&mut self, stage: &mut Stage<'_>, element: Element) {
        let Some(sounding) = self.sounding else {
            return;
        };
        let clash = stage
            .harmony
            .change_in(stage.now)
            .filter(|step| {
                let class = sounding.note.pitch.class();
                // The notes of percussion are names of drums, not pitches.
                element != Element::Percussion
                    && class != step.voicing.root
                    && !step.voicing.open_tones().contains(class)
            })
            .map(|step| step.start);
        let end = stage.now.due(sounding.end);
        let time = if stage.plays(element) {
            clash.into_iter().chain(end).min()
        } else {
            Some(stage.now.time())
        };
        if let Some(time) = time {
            stage.release(time, element, sounding.note);
            self.sounding = None;
        }
    }
}
