//! When another short echo takes over, and which phrases come back from the long one.

use serde::{Deserialize, Serialize};

use super::{USUAL_TEMPERATURE, line::LONGEST_FIGURE, plan::Harmony, stage::Stage};
use crate::{
    audio::BLOCK,
    echo::{LongEcho, Repeats, ShortEcho},
    element::Element,
    event::Event,
    harmony::PitchClass,
    time::{SampleTime, seconds},
};

/// Time from one short echo to the other at the usual temperature, in blocks: from 4 to 8 minutes.
/// Twice the temperature halves it.
const BETWEEN: (u32, u32) = (blocks(4 * 60), blocks(8 * 60));

/// One in this many phrases asks for the long echo. It gets it if its repeats fit.
const ONE_IN: u32 = 6;

/// The distances to choose from, in bars. If the repeats do not fit at one of them, the next
/// shorter one may do.
const BARS: [u32; 3] = [4, 2, 1];

/// Time that a struck note goes on ringing softly after the harmony counts it as faded.
const RINGS_ON: u64 = seconds(8);

const fn blocks(length: u32) -> u32 {
    (seconds(length) / BLOCK as u64) as u32
}

/// The short echo in use and the phrase in the long one.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Echoes {
    short: ShortEcho,
    /// How often the short echo has changed.
    changes: u32,
    /// Temperature of every block since then, added up. The next change comes when it is high
    /// enough.
    warmth: u64,
    /// None while the long echo rests.
    phrase: Option<Phrase>,
    /// When the phrase before has faded out. Another one would cut it off until then.
    silent: SampleTime,
}

/// The notes of a figure and the time they need to fade.
pub(super) type Ringing = [Option<RingingNote>; LONGEST_FIGURE];

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) struct RingingNote {
    pub(super) class: PitchClass,
    pub(super) start: SampleTime,
    pub(super) faded: SampleTime,
}

/// A phrase that the long echo repeats.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Phrase {
    repeats: Repeats,
    /// Whether it still goes on.
    is_open: bool,
    /// What it has played so far.
    notes: Ringing,
    /// When nothing is left of its repeats.
    over: SampleTime,
}

impl Echoes {
    /// Moves on to the block that starts now.
    pub(super) fn follow(&mut self, stage: &mut Stage<'_>) {
        let now = stage.now.time();
        self.warmth += u64::from(stage.controls.temperature().thousandths());
        if self.warmth >= self.due(stage) {
            self.short = self.short.other();
            self.changes += 1;
            self.warmth = 0;
            stage.emit(now, Event::ShortEcho(self.short));
        }

        // The harmony that was planned when the phrase began may have changed since. New chords
        // leave the echo at least 15 seconds to fall silent before a repeat could clash.
        let is_done = |phrase: &mut Phrase| {
            let mut notes = phrase.notes.iter().flatten();
            now >= phrase.over || !notes.all(|note| fits(note, phrase.repeats, stage.harmony, now))
        };
        if self.phrase.take_if(is_done).is_some() {
            self.silent = now + u64::from(Repeats::FADE);
            stage.emit(now, Event::LongEcho(LongEcho::Ends));
        }
    }

    /// The warmth at which the short echo changes.
    fn due(&self, stage: &Stage<'_>) -> u64 {
        let (shortest, longest) = BETWEEN;
        let slot = u64::from(self.changes);
        let chance = stage.chance;
        let more = chance.choose(Element::Noise, slot, "next echo", longest - shortest);
        u64::from(USUAL_TEMPERATURE) * u64::from(shortest + more)
    }

    /// Whether the figure that an element plays in this turn would like to be repeated.
    ///
    /// While the tempo glides, a bar has no length to go by.
    pub(super) fn is_wanted(&self, element: Element, turn: u64, stage: &Stage<'_>) -> bool {
        self.phrase.is_none()
            && stage.now.time() >= self.silent
            && stage.now.tempo() == stage.controls.tempo()
            && stage.chance.choose(element, turn, "long echo", ONE_IN) == 0
    }

    /// Opens the long echo for a figure that is about to start, if its repeats fit the chords that
    /// they meet. Of several ways to repeat it, the one with more repeats is taken.
    pub(super) fn open(
        &mut self,
        element: Element,
        turn: u64,
        start: SampleTime,
        figure: &Ringing,
        stage: &mut Stage<'_>,
    ) {
        let count = BARS.len() as u32;
        let first = stage.chance.choose(element, turn, "bars", count) as usize;
        let (now, tempo, harmony) = (stage.now.time(), stage.now.tempo(), stage.harmony);
        let short = self.short;
        let notes = || figure.iter().flatten();
        let Some(faded) = notes().map(|note| note.faded).max() else {
            return;
        };
        let suits = |repeats: &Repeats| {
            faded + repeats.length() <= harmony.known_until()
                && notes().all(|note| fits(note, *repeats, harmony, now))
        };
        let distances = BARS[first..].iter();
        let mut ways = distances.flat_map(|&bars| {
            let every = Repeats::every(bars, tempo, short);
            (1..=every.count)
                .rev()
                .map(move |count| Repeats { count, ..every })
        });
        if let Some(repeats) = ways.find(suits) {
            self.phrase = Some(Phrase {
                repeats,
                is_open: true,
                notes: Ringing::default(),
                over: faded + repeats.length() + RINGS_ON,
            });
            let opens = LongEcho::Opens { element, repeats };
            stage.emit(start, Event::LongEcho(opens));
        }
    }

    /// Takes in a note of the phrase as it is played.
    pub(super) fn hear(&mut self, note: RingingNote) {
        if let Some(phrase) = self.phrase.as_mut().filter(|phrase| phrase.is_open) {
            phrase.over = phrase
                .over
                .max(note.faded + phrase.repeats.length() + RINGS_ON);
            if let Some(free) = phrase.notes.iter_mut().find(|note| note.is_none()) {
                *free = Some(note);
            }
        }
    }

    /// Ends the phrase, because another figure may begin.
    pub(super) fn close(&mut self, stage: &mut Stage<'_>) {
        if let Some(phrase) = self.phrase.as_mut().filter(|phrase| phrase.is_open) {
            phrase.is_open = false;
            stage.emit(stage.now.time(), Event::LongEcho(LongEcho::Closes));
        }
    }
}

/// Whether every repeat of a note, as far as it is still to come, belongs to all chords that sound
/// before it has faded. The note itself follows the same rule.
fn fits(note: &RingingNote, repeats: Repeats, harmony: &Harmony, now: SampleTime) -> bool {
    (1..=repeats.count).all(|number| {
        let later = u64::from(number) * u64::from(repeats.delay);
        let (start, faded) = (note.start + later, note.faded + later);
        let tones = harmony.tones_between(start.max(now), faded);
        faded <= now || tones.contains(note.class)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chance::Chance,
        composer::{cast::Cast, plan::Wishes},
        scenes::{Course, Scene},
        transport::Transport,
    };

    #[test]
    fn opens_only_as_far_as_the_chords_are_known() {
        let controls = Scene::Everyday.controls();
        let controls = controls.musical(Course::Free);
        let (now, chance) = (Transport::start(controls.tempo()), Chance::new(1));
        let harmony = Harmony::new(now, Wishes::of(controls, now.time()), chance);
        // How a note comes back whose first repeat, one bar later, ends some ticks after the
        // known chords.
        let repeats = |beyond: u64| {
            let end = harmony.known_until().0 + beyond;
            let [start, faded] = [end - seconds(1), end].map(SampleTime);
            let tones = harmony.tones_between(start, faded);
            let bar = seconds(4);
            let note = RingingNote {
                class: tones.iter().next().expect("a note of the chord"),
                start: SampleTime(start.0 - bar),
                faded: SampleTime(faded.0 - bar),
            };
            let mut figure = Ringing::default();
            figure[0] = Some(note);
            let mut events = Vec::new();
            let mut stage = Stage {
                now,
                controls,
                chance,
                harmony: &harmony,
                cast: &Cast::default(),
                next_note: &mut 0,
                events: &mut events,
            };
            let mut echoes = Echoes::default();
            echoes.open(Element::Bells, 0, now.time(), &figure, &mut stage);
            echoes.phrase.map(|phrase| phrase.repeats)
        };
        let once = Repeats {
            delay: seconds(4) as u32,
            count: 1,
        };
        assert_eq!(repeats(0), Some(once));
        assert_eq!(repeats(1), None);
    }
}
