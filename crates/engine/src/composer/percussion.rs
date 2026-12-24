//! Muted percussion: patterns that return every two bars, in stretches of several minutes with long
//! rests between them. Like the bass, it stays on the beat at any pulse.

use serde::{Deserialize, Serialize};

use super::{
    bass::{PATTERN, SECTION, VARIATION},
    line::{Figure, Line, Planned, TICK, Tone},
    stage::Stage,
};
use crate::{
    chance::Chance,
    element::Element,
    event::Velocity,
    instruments::Drum::{self, Brush, Tap, Thud},
    scenes::Amount,
    time::{SampleTime, seconds},
};

/// The shortest and the longest stretch. Its first and last strokes are up to a pattern away from
/// its ends, which still leaves 6 minutes.
const STRETCH: (u64, u64) = (seconds(7 * 60), seconds(12 * 60));

/// The shortest and the longest rest. None is shorter than a stretch.
const REST: (u64, u64) = (seconds(12 * 60), seconds(15 * 60));

/// Time at both ends of a stretch in which each pattern has only one stroke.
const THIN: u64 = seconds(25);

/// How many patterns are possible at one setting of the pulse.
const CHOICES: usize = 4;

/// Start and length in ticks, and the drum.
type Pattern = &'static [(u64, u64, Drum)];

/// From one brushed swell to six strokes in two bars. The bass plays on the first beat of every
/// pattern, so the percussion never does.
const PATTERNS: [Pattern; 12] = [
    &[(36, 24, Brush)],
    &[(12, 24, Brush)],
    &[(24, 24, Brush), (72, 24, Brush)],
    &[(12, 24, Brush), (60, 24, Brush)],
    &[(24, 12, Thud), (60, 24, Brush)],
    &[(36, 24, Brush), (72, 12, Thud), (84, 6, Tap)],
    &[(24, 12, Thud), (60, 6, Tap), (72, 12, Thud)],
    &[(12, 6, Tap), (24, 12, Thud), (60, 24, Brush)],
    &[
        (24, 12, Thud),
        (36, 24, Brush),
        (72, 12, Thud),
        (84, 6, Tap),
    ],
    &[(12, 6, Tap), (24, 12, Thud), (60, 6, Tap), (72, 24, Brush)],
    &[
        (12, 6, Tap),
        (24, 12, Thud),
        (42, 6, Tap),
        (60, 6, Tap),
        (72, 12, Thud),
    ],
    &[
        (12, 6, Tap),
        (24, 12, Thud),
        (36, 24, Brush),
        (60, 6, Tap),
        (72, 12, Thud),
        (84, 6, Tap),
    ],
];

/// When the percussion plays and when it rests.
///
/// A stretch begins as soon as the listener switches the percussion on. From then on, stretches and
/// rests take turns.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Stretches {
    /// None while the percussion is off.
    current: Option<Stretch>,
    /// How many stretches and rests there have been.
    count: u32,
}

/// A stretch, or the rest after one.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Stretch {
    plays: bool,
    since: SampleTime,
    /// How long it is meant to last.
    length: u64,
}

impl Stretches {
    /// Decides whether the percussion plays from now on. A turn waits until something else `may
    /// change`, but a stretch never gets longer than the longest one.
    pub(super) fn follow(
        &mut self,
        now: SampleTime,
        is_on: bool,
        may_change: bool,
        chance: Chance,
    ) -> bool {
        let plays = match self.current {
            _ if !is_on => {
                self.current = None;
                return false;
            }
            None => true,
            Some(Stretch {
                plays,
                since,
                length,
            }) => {
                let past = now - since;
                let is_due = past >= length && (may_change || plays && past >= STRETCH.1);
                if !is_due {
                    return plays;
                }
                !plays
            }
        };
        let (shortest, longest) = if plays { STRETCH } else { REST };
        let choices = (longest - shortest) as u32;
        let more = chance.choose(Element::Percussion, self.count.into(), "stretch", choices);
        self.count += 1;
        self.current = Some(Stretch {
            plays,
            since: now,
            length: shortest + u64::from(more),
        });
        plays
    }

    /// Whether the percussion is to enter or leave by itself within this time.
    pub(super) fn turn_within(&self, now: SampleTime, time: u64) -> bool {
        self.current
            .is_some_and(|current| current.since + current.length < now + time)
    }

    /// Whether a stretch has just begun or is about to end.
    fn is_thin(&self, now: SampleTime) -> bool {
        let has_begun = |current: Stretch| now - current.since < THIN;
        self.current.is_some_and(has_begun) || self.turn_within(now, THIN)
    }
}

/// The percussion and the repeat of the pattern it is playing.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Percussion {
    line: Line,
    /// None while it rests.
    written: Option<u64>,
}

impl Percussion {
    pub(super) fn play(&mut self, stage: &mut Stage<'_>) {
        let plays = stage.plays(Element::Percussion);
        let repeat = plays.then(|| stage.now.stretch(PATTERN));
        if self.written != repeat {
            self.written = repeat;
            let figure = repeat.map(|repeat| {
                let figure = write(repeat, stage.controls.pulse(), stage.chance);
                let is_thin = stage.cast.stretches().is_thin(stage.now.time());
                rest_of(figure, stage.now.position(), is_thin)
            });
            self.line.set(figure.unwrap_or_default());
        }
        self.line
            .play(stage, Element::Percussion, |_, moment| match moment.tone {
                Tone::Drum(drum) => Some(drum.pitch()),
                _ => None,
            });
    }
}

/// The strokes of one repeat.
fn write(repeat: u64, pulse: Amount, chance: Chance) -> Figure {
    let choose = |slot, purpose, count| chance.choose(Element::Percussion, slot, purpose, count);
    let sparsest = (PATTERNS.len() - CHOICES) * usize::from(pulse.thousandths()) / 1000;
    let choice = choose(repeat / SECTION, "pattern", CHOICES as u32) as usize;
    let pattern = PATTERNS[sparsest + choice];

    let variation = choose(repeat / VARIATION, "variation", 5);
    let mut figure = Figure::default();
    for (index, (planned, &stroke)) in figure.iter_mut().zip(pattern).enumerate() {
        let (start, length, mut drum) = stroke;
        if index > 0 && index == pattern.len() - 1 {
            match variation {
                0 => continue,
                1 => {
                    drum = match drum {
                        Thud => Tap,
                        Tap | Brush => Brush,
                    }
                }
                _ => {}
            }
        }
        let start = repeat * PATTERN / TICK + start;
        let softest = match drum {
            Thud => 88,
            Tap => 66,
            Brush => 76,
        };
        *planned = Some(Planned {
            start: start * TICK,
            end: (start + length) * TICK,
            velocity: Velocity(softest + choose(start, "strength", 13) as u8),
            tone: Tone::Drum(drum),
        });
    }
    figure
}

/// The strokes from a position on, or only the first of them. Whoever joins in the middle of a
/// pattern leaves out what is over, because catching up would be off the beat.
fn rest_of(mut figure: Figure, position: u64, is_thin: bool) -> Figure {
    let mut heard = 0;
    for stroke in &mut figure {
        stroke.take_if(|stroke| stroke.start < position || is_thin && heard > 0);
        heard += usize::from(stroke.is_some());
    }
    figure
}
