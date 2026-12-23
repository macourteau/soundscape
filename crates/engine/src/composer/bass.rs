//! The bass: a slow floor of long notes, or a plucked pattern. It stays on the beat at any pulse,
//! because loose timing stands out most in the lowest voice.

use serde::{Deserialize, Serialize};

use super::{
    clock::{BAR, TICK},
    held::LOW_RANGE_ENDS,
    line::{
        Figure, Line, Moment, Planned,
        Tone::{self, Color, Fifth, Octave, Root},
    },
    stage::Stage,
};
use crate::{
    chance::Chance,
    element::Element,
    event::Velocity,
    harmony::Pitch,
    scenes::{Amount, BassStyle},
};

/// Patterns are two bars long.
const PATTERN: u64 = 2 * BAR;

/// Repeats before another pattern is chosen: about four minutes at the default tempo.
const SECTION: u64 = 32;

/// Repeats before the small change to the pattern is chosen again.
const VARIATION: u64 = 4;

/// One repeat in this many rests after its first note.
const REST_ONE_IN: u32 = 6;

/// How many patterns are possible at one setting of the pulse.
const CHOICES: usize = 4;

/// Roots and fifths are within the octave above this pitch: G1, 49 Hz.
const LOWEST: Pitch = Pitch(31);

/// Start and length in ticks, and the note.
type Pattern = &'static [(u64, u64, Tone)];

/// From one long note to four notes in two bars.
const LONG: [Pattern; 11] = [
    &[(0, 96, Root)],
    &[(0, 72, Root)],
    &[(0, 48, Root), (48, 48, Fifth)],
    &[(0, 72, Root), (72, 24, Fifth)],
    &[(0, 36, Root), (48, 48, Fifth)],
    &[(0, 60, Root), (60, 36, Color)],
    &[(0, 36, Root), (36, 60, Fifth)],
    &[(0, 48, Root), (48, 36, Fifth), (84, 12, Octave)],
    &[(0, 36, Root), (36, 36, Octave), (72, 24, Fifth)],
    &[(0, 24, Root), (36, 12, Root), (48, 48, Fifth)],
    &[
        (0, 24, Root),
        (24, 24, Fifth),
        (48, 36, Root),
        (84, 12, Color),
    ],
];

/// From three to five short notes in two bars.
const PLUCKED: [Pattern; 9] = [
    &[(0, 18, Root), (36, 12, Fifth), (48, 24, Root)],
    &[(0, 18, Root), (48, 18, Fifth), (72, 18, Octave)],
    &[(0, 12, Root), (36, 12, Octave), (60, 18, Fifth)],
    &[
        (0, 18, Root),
        (18, 18, Fifth),
        (48, 18, Root),
        (72, 12, Color),
    ],
    &[
        (0, 8, Root),
        (16, 8, Fifth),
        (32, 12, Octave),
        (48, 24, Root),
    ],
    &[
        (0, 12, Root),
        (24, 12, Root),
        (48, 12, Fifth),
        (84, 6, Octave),
    ],
    &[
        (0, 12, Root),
        (36, 6, Root),
        (48, 12, Octave),
        (72, 12, Fifth),
    ],
    &[
        (0, 12, Root),
        (18, 12, Fifth),
        (36, 12, Octave),
        (48, 18, Root),
        (84, 6, Fifth),
    ],
    &[
        (0, 12, Root),
        (24, 6, Root),
        (36, 12, Octave),
        (48, 12, Fifth),
        (72, 12, Color),
    ],
];

/// The bass and the repeat of the pattern it is playing.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Bass {
    line: Line,
    written: Option<(u64, BassStyle)>,
}

impl Bass {
    pub(super) fn play(&mut self, stage: &mut Stage<'_>) {
        let style = stage.controls.bass_style();
        let now = (stage.clock.stretch(PATTERN), style);
        if self.written.replace(now) != Some(now) {
            let (repeat, style) = now;
            self.line
                .set(write(repeat, style, stage.controls.pulse(), stage.chance));
        }
        self.line.play(stage, Element::Bass, |stage, moment| {
            Some(pitch(stage, moment))
        });
    }
}

/// The notes of one repeat.
fn write(repeat: u64, style: BassStyle, pulse: Amount, chance: Chance) -> Figure {
    let choose = |slot, purpose, count| chance.choose(Element::Bass, slot, purpose, count);
    let patterns: &[Pattern] = match style {
        BassStyle::Long => &LONG,
        BassStyle::Plucked => &PLUCKED,
    };
    let sparsest = (patterns.len() - CHOICES) * usize::from(pulse.thousandths()) / 1000;
    let choice = choose(repeat / SECTION, "pattern", CHOICES as u32) as usize;
    let pattern = patterns[sparsest + choice];

    let last = pattern.len() - 1;
    let variation = choose(repeat / VARIATION, "variation", 6);
    let rests = choose(repeat, "rest", REST_ONE_IN) == 0;
    let mut figure = Figure::default();
    for (index, (planned, &note)) in figure.iter_mut().zip(pattern).enumerate() {
        let (mut start, length, mut tone) = note;
        let end = start + length;
        let is_last = index == last;
        match variation {
            0 if is_last && last > 0 => continue,
            1 if is_last => {
                tone = match tone {
                    Fifth => Octave,
                    Root | Octave => Fifth,
                    _ => Root,
                }
            }
            2 if is_last && length > 12 => start += 6,
            _ => {}
        }
        if rests && index > 0 {
            continue;
        }
        let from = repeat * PATTERN;
        *planned = Some(Planned {
            start: from + start * TICK,
            end: from + end * TICK,
            velocity: strength(style, start, pulse, {
                choose(repeat * PATTERN / TICK + start, "strength", 9) as u8
            }),
            tone,
        });
    }
    figure
}

/// Plucked notes between the bar lines are weaker, more so with a clear pulse.
fn strength(style: BassStyle, start: u64, pulse: Amount, variation: u8) -> Velocity {
    let accent = match style {
        BassStyle::Plucked if !(start * TICK).is_multiple_of(BAR) => 6 + pulse.thousandths() / 50,
        _ => 0,
    };
    Velocity(100 + variation - 4 - accent as u8)
}

fn pitch(stage: &Stage<'_>, moment: Moment) -> Pitch {
    let voicing = stage.harmony.at(moment.start).voicing;
    let tones = voicing.open_tones();
    let root = voicing.root.at_or_above(LOWEST);
    let fifth = voicing.root.up(7);
    let low = |pitch: &Pitch| *pitch < LOW_RANGE_ENDS;
    let octave = Some(root.up(12)).filter(low);
    let color = tones.iter();
    let color = color
        .filter(|&class| class != voicing.root && class != fifth)
        .map(|class| class.at_or_above(root))
        .min()
        .filter(low);
    let other = match moment.tone {
        Fifth if tones.contains(fifth) => Some(fifth.at_or_above(LOWEST)),
        Octave => octave,
        Color => color,
        _ => None,
    };
    other.unwrap_or(root)
}
