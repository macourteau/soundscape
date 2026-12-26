//! The bass: a slow floor of long notes, or a plucked pattern. It stays on the beat at any pulse,
//! because loose timing stands out most in the lowest voice.

use serde::{Deserialize, Serialize};

use super::{
    held::LOW_RANGE_ENDS,
    line::{
        Figure, Line, Moment, Planned, TICK,
        Tone::{self, Color, Fifth, Octave, Root},
    },
    stage::Stage,
};
use crate::{
    chance::Chance,
    element::Element,
    event::Velocity,
    harmony::Pitch,
    instruments::InstrumentId,
    scenes::{Amount, BassStyle, MusicalControls},
    transport::Transport,
};

/// Patterns are two bars long. The percussion shares this and the next two, so that both move on
/// together. It also fits its strokes to the [`rhythm`].
pub(super) const PATTERN: u64 = 2 * Transport::BAR;

/// Repeats before another pattern is chosen: about four minutes at the default tempo.
pub(super) const SECTION: u64 = 32;

/// Repeats before the small change to the pattern is chosen again.
pub(super) const VARIATION: u64 = 4;

/// One repeat in this many rests after its first note.
const REST_ONE_IN: u32 = 6;

/// Ticks in an eighth note.
pub(super) const EIGHTH: u64 = 6;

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
        let repeat = stage.now.stretch(PATTERN);
        if self.written.replace((repeat, style)) != Some((repeat, style)) {
            self.line
                .set(write(repeat, style, stage.controls.pulse(), stage.chance));
        }
        self.line.play(stage, Element::Bass, |stage, moment| {
            Some(pitch(stage, moment))
        });
    }
}

/// Whether an instrument is made for a style: long notes need one that does not fade by itself, and
/// plucked patterns one that is quickly there. Some suit both.
pub(super) fn suits(instrument: InstrumentId, style: BassStyle) -> bool {
    /// In seconds. Softer attacks would swell where a pattern needs a pluck.
    const QUICK: f32 = 0.1;
    let profile = &instrument.definition().profile;
    match style {
        BassStyle::Long => profile.sustain > 0.0,
        BassStyle::Plucked => profile.attack < QUICK,
    }
}

/// Where the notes of one repeat start, in ticks from its first beat. The percussion follows them,
/// whether or not the bass is heard.
pub(super) fn rhythm(
    repeat: u64,
    controls: MusicalControls<'_>,
    chance: Chance,
) -> impl Iterator<Item = u64> + Clone {
    let figure = write(repeat, controls.bass_style(), controls.pulse(), chance);
    let notes = figure.into_iter().flatten();
    notes.map(move |note| (note.start - repeat * PATTERN) / TICK)
}

/// Whether all notes of the pattern that this repeat belongs to are on eighths. It is the same for the
/// whole section, also where the bass rests or plays a variation.
pub(super) fn is_even(repeat: u64, controls: MusicalControls<'_>, chance: Chance) -> bool {
    let pattern = pattern(repeat, controls.bass_style(), controls.pulse(), chance);
    let mut starts = pattern.iter().map(|&(start, ..)| start);
    starts.all(|start| start.is_multiple_of(EIGHTH))
}

/// The pattern that this repeat belongs to.
fn pattern(repeat: u64, style: BassStyle, pulse: Amount, chance: Chance) -> Pattern {
    let patterns: &[Pattern] = match style {
        BassStyle::Long => &LONG,
        BassStyle::Plucked => &PLUCKED,
    };
    let sparsest = (patterns.len() - CHOICES) * usize::from(pulse.thousandths()) / 1000;
    let choice = chance.choose(Element::Bass, repeat / SECTION, "pattern", CHOICES as u32);
    patterns[sparsest + choice as usize]
}

/// The notes of one repeat.
fn write(repeat: u64, style: BassStyle, pulse: Amount, chance: Chance) -> Figure {
    let choose = |slot, purpose, count| chance.choose(Element::Bass, slot, purpose, count);
    let pattern = pattern(repeat, style, pulse, chance);

    let last = pattern.len() - 1;
    let variation = choose(repeat / VARIATION, "variation", 6);
    let rests = choose(repeat, "rest", REST_ONE_IN) == 0;
    let mut figure = Figure::default();
    for (index, (planned, &note)) in figure.iter_mut().zip(pattern).enumerate() {
        let (mut start, length, mut tone) = note;
        let end = start + length;
        let is_last = index == last;
        match variation {
            0 if is_last && index > 0 => continue,
            1 if is_last => {
                tone = match tone {
                    Fifth => Octave,
                    Root | Octave => Fifth,
                    _ => Root,
                }
            }
            2 if is_last && index > 0 && length > 12 => start += 6,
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
        BassStyle::Plucked if !(start * TICK).is_multiple_of(Transport::BAR) => {
            6 + pulse.thousandths() / 50
        }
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

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::instruments::InstrumentSet;

    const REPEATS: u64 = 40 * SECTION;

    /// The notes of one repeat: start in ticks from its first beat, note and strength.
    fn notes(style: BassStyle, pulse: u16, repeat: u64) -> Vec<(u64, Tone, u8)> {
        let pulse = Amount::try_from(pulse).expect("a valid amount");
        let figure = write(repeat, style, pulse, Chance::new(1));
        let relative = |note: Planned| {
            assert!(note.start < note.end && note.end <= (repeat + 1) * PATTERN);
            let start = (note.start - repeat * PATTERN) / TICK;
            (start, note.tone, note.velocity.0)
        };
        figure.into_iter().flatten().map(relative).collect()
    }

    fn rhythm(style: BassStyle, pulse: u16, repeat: u64) -> Vec<(u64, Tone)> {
        let notes = notes(style, pulse, repeat).into_iter();
        notes.map(|(start, tone, _)| (start, tone)).collect()
    }

    #[test]
    fn quick_basses_that_can_be_held_suit_both_styles() {
        use InstrumentId::{Round, Rubber, Velvet};
        let styles = |id| [BassStyle::Long, BassStyle::Plucked].map(|style| suits(id, style));
        for (id, expected) in [
            (Round, [true, false]),
            (Rubber, [false, true]),
            (Velvet, [true, true]),
        ] {
            assert_eq!(styles(id), expected, "{id:?}");
        }
        for id in InstrumentSet::all_for(Element::Bass).iter() {
            assert!(styles(id).contains(&true), "{id:?} would never be heard");
        }
    }

    #[test]
    fn pattern_stays_for_a_section_with_small_variations() {
        for section in 0..40 {
            let repeats: Vec<_> = (section * SECTION..(section + 1) * SECTION)
                .map(|repeat| rhythm(BassStyle::Plucked, 500, repeat))
                .collect();
            let home = PLUCKED.iter().find(|pattern| {
                repeats.iter().all(|repeat| {
                    let kept = pattern
                        .iter()
                        .filter(|&&(start, _, tone)| repeat.contains(&(start, tone)));
                    repeat.len() == 1 || kept.count() + 1 >= pattern.len()
                })
            });
            assert!(home.is_some(), "section {section} has no single pattern");
            for four in repeats.chunks(VARIATION as usize) {
                let mut full = four.iter().filter(|repeat| repeat.len() > 1);
                let first = full.next();
                assert!(full.all(|repeat| Some(repeat) == first));
            }
        }
    }

    #[test]
    fn patterns_vary_and_rest() {
        let all: Vec<_> = (0..REPEATS)
            .map(|repeat| rhythm(BassStyle::Plucked, 500, repeat))
            .collect();
        let rests = all.iter().filter(|repeat| repeat.len() == 1).count() as u64;
        assert!((REPEATS / 8..REPEATS / 5).contains(&rests), "{rests}");
        let mut distinct: Vec<_> = Vec::new();
        for repeat in all.iter().filter(|repeat| repeat.len() > 1) {
            if !distinct.contains(&repeat) {
                distinct.push(repeat);
            }
        }
        // Four patterns, each with its three variations.
        assert!((12..=16).contains(&distinct.len()), "{}", distinct.len());
    }

    #[test]
    fn variations_change_the_last_note_only() {
        let all = |style, pulse| {
            let repeats = (0..REPEATS).map(|repeat| rhythm(style, pulse, repeat));
            repeats.collect::<HashSet<_>>()
        };
        let mut expected = HashSet::from([vec![(0, Root)], vec![(0, Fifth)]]);
        for last in [
            (48, Fifth),
            (48, Octave),
            (54, Fifth),
            (72, Fifth),
            (72, Octave),
            (78, Fifth),
        ] {
            expected.insert(vec![(0, Root), last]);
        }
        assert_eq!(all(BassStyle::Long, 0), expected);

        // Short last notes do not come late.
        let written = |note: &(u64, Tone)| PLUCKED.iter().any(|p| p.iter().any(|n| n.0 == note.0));
        let clear_pulse = all(BassStyle::Plucked, 1000);
        assert!(clear_pulse.iter().flatten().all(written));
    }

    #[test]
    fn clearer_pulse_means_more_notes() {
        for style in [BassStyle::Long, BassStyle::Plucked] {
            let count = |pulse| {
                let repeats = 0..REPEATS;
                repeats.map(|r| notes(style, pulse, r).len()).sum::<usize>() as f64
            };
            assert!(count(1000) > count(0) * 1.2, "{style:?}");
        }
    }

    #[test]
    fn plucked_notes_are_strongest_on_the_bar_line() {
        let strengths = |pulse, on_bar_line| {
            let notes = (0..REPEATS).flat_map(|repeat| notes(BassStyle::Plucked, pulse, repeat));
            let chosen: Vec<_> = notes
                .filter(|(start, ..)| (start % 48 == 0) == on_bar_line)
                .map(|(.., strength)| strength)
                .collect();
            (chosen.iter().min().copied(), chosen.iter().max().copied())
        };
        for pulse in [0, 1000] {
            assert_eq!(strengths(pulse, true), (Some(96), Some(104)));
        }
        assert_eq!(strengths(0, false), (Some(90), Some(98)));
        assert_eq!(strengths(1000, false), (Some(70), Some(78)));
    }
}
