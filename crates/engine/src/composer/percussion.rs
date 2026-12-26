//! Muted percussion: patterns that return every two bars, in stretches of several minutes with long
//! rests between them. Like the bass, it stays on the beat at any pulse.
//!
//! The low drum says where the bars begin. Its other strokes fall together with notes of the bass or
//! halfway through a bar, and the other drums go around them.

use serde::{Deserialize, Serialize};

use super::{
    bass::{self, EIGHTH, PATTERN, SECTION, VARIATION},
    line::{Figure, Line, Planned, TICK, Tone},
    stage::Stage,
};
use crate::{
    chance::Chance,
    element::Element,
    event::Velocity,
    instruments::Drum::{self, Brush, Crash, EchoingHat, Hat, ReverseCrash, Tap, Thud},
    scenes::{BassStyle, MusicalControls},
    time::{SampleTime, seconds},
    transport::Transport,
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

/// Ticks in a bar and in a pattern. Two strokes are at least an [`EIGHTH`] apart.
const BAR: u64 = Transport::BAR / TICK;
const PATTERN_TICKS: usize = (PATTERN / TICK) as usize;

/// Start in ticks, and the drum.
type Pattern = &'static [(u64, Drum)];

/// From one brushed stroke to six strokes in two bars. The low drum plays on the first beat of a bar
/// or halfway through it.
///
/// Where the tap plays, it does so halfway through both bars. In only one of them, or at another
/// place in each, it sounds like a stroke off the beat and not like an answer to the low drum.
const PATTERNS: [Pattern; 12] = [
    &[(24, Brush)],
    &[(0, Brush)],
    &[(24, Brush), (72, Brush)],
    &[(0, Brush), (72, Brush)],
    &[(0, Thud), (72, Brush)],
    &[(0, Thud), (48, Thud), (72, Brush)],
    &[(0, Thud), (24, Brush), (48, Thud), (72, Brush)],
    &[(0, Thud), (24, Tap), (48, Thud), (72, Tap), (84, Brush)],
    &[(0, Thud), (24, Tap), (36, Brush), (48, Thud), (72, Tap)],
    &[(0, Thud), (24, Brush), (48, Thud), (60, Brush), (72, Brush)],
    &[(0, Thud), (24, Tap), (48, Thud), (60, Brush), (72, Tap)],
    &[
        (0, Thud),
        (24, Tap),
        (36, Brush),
        (48, Thud),
        (72, Tap),
        (84, Brush),
    ],
];

/// The same with hats, for sections of their own.
const WITH_HATS: [Pattern; 6] = [
    &[(0, Thud), (42, Hat), (72, Brush), (90, Hat)],
    &[(0, Thud), (18, Hat), (48, Thud), (66, Hat)],
    &[
        (0, Thud),
        (24, Tap),
        (42, Hat),
        (48, Thud),
        (72, Tap),
        (90, Hat),
    ],
    &[
        (0, Thud),
        (18, Hat),
        (42, Hat),
        (48, Thud),
        (66, Hat),
        (72, Brush),
    ],
    &[
        (0, Thud),
        (12, Hat),
        (24, Tap),
        (36, Hat),
        (48, Thud),
        (60, Hat),
        (72, Tap),
    ],
    &[
        (0, Thud),
        (18, Hat),
        (24, Tap),
        (42, Hat),
        (48, Thud),
        (72, Tap),
        (90, Hat),
    ],
];

/// Patterns whose hats echo. They have few strokes, because the repeats fill the rest.
const WITH_ECHOES: [Pattern; 4] = [
    &[(0, Thud), (24, EchoingHat)],
    &[(0, Thud), (18, EchoingHat), (48, Thud)],
    &[(0, Thud), (48, Thud), (66, EchoingHat)],
    &[(0, Thud), (48, Thud), (72, EchoingHat)],
];

/// One in this many sections begins with a crash, and one in as many is led in by a reverse crash.
const SECTIONS: u32 = 3;

/// One in this many stretches begins with a crash.
const STRETCHES: u32 = 2;

/// One in this many chords is led in by a reverse crash.
const CHORDS: u32 = 12;

/// The shortest and the longest swell of a reverse crash, in beats.
const SWELL: (u64, u64) = (3, 8);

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

    pub(super) fn is_resting(&self) -> bool {
        self.current.is_some_and(|current| !current.plays)
    }

    /// Whether the pattern from this position on is the first whole one of the stretch.
    fn begins_with(&self, first: u64, now: Transport) -> bool {
        self.current.is_some_and(|current| {
            let past = (now.time() - current.since) * u64::from(now.tempo().milli_bpm());
            now.position() + PATTERN > first + past
        })
    }

    /// Whether a stretch has just begun or is about to end.
    fn is_thin(&self, now: SampleTime) -> bool {
        let has_begun = |current: Stretch| now - current.since < THIN;
        self.current.is_some_and(has_begun) || self.turn_within(now, THIN)
    }
}

/// The percussion, the repeat of the pattern it is playing and the style of the bass that it goes
/// with.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Percussion {
    drums: Line,
    /// Cymbals ring under the drums.
    cymbals: Line,
    /// None while it rests.
    written: Option<(u64, BassStyle)>,
}

impl Percussion {
    pub(super) fn play(&mut self, stage: &mut Stage<'_>) {
        if stage.plays(Element::Percussion) {
            self.write(stage);
        } else if self.written.take().is_some() {
            self.drums.set(Figure::default());
            self.cymbals.set(Figure::default());
        }
        for line in [&mut self.drums, &mut self.cymbals] {
            line.play(stage, Element::Percussion, |_, moment| match moment.tone {
                Tone::Drum(drum) => Some(drum.pitch()),
                _ => None,
            });
        }
    }

    /// Writes the next repeat when it begins, and the drums also when the bass changes its style,
    /// because then it plays another pattern from this block on.
    fn write(&mut self, stage: &Stage<'_>) {
        let repeat = stage.now.stretch(PATTERN);
        let style = stage.controls.bass_style();
        let before = self.written.replace((repeat, style));
        if before == Some((repeat, style)) {
            return;
        }
        let is_thin = stage.cast.stretches().is_thin(stage.now.time());
        let position = stage.now.position();
        let mut strokes = write(repeat, is_thin, stage.controls, stage.chance);
        if before.is_none_or(|(before, _)| before != repeat) {
            let cymbals = write_cymbals(repeat, is_thin, stage);
            self.cymbals.set(rest_of(cymbals, position, false));
        } else if let Some(last) = self.drums.last_start() {
            // The new pattern must not follow on the heels of the old one.
            let is_played = is_thin && last >= repeat * PATTERN;
            let next = last + EIGHTH * TICK;
            strokes = strokes.map(|stroke| stroke.filter(|new| !is_played && new.start >= next));
        }
        self.drums.set(rest_of(strokes, position, is_thin));
    }
}

/// The cymbals of one repeat: a crash on its first beat, and a reverse crash that swells into a
/// chord or a section. Both are rare.
fn write_cymbals(repeat: u64, is_thin: bool, stage: &Stage<'_>) -> Figure {
    let choose = |slot, purpose, count| {
        stage
            .chance
            .choose(Element::Percussion, slot, purpose, count)
    };
    let stroke = |drum, start: u64, end: u64| {
        let softer = choose(start / TICK, "strength", 45) as u8;
        Planned {
            start,
            end,
            velocity: Velocity(110 - softer),
            tone: Tone::Drum(drum),
        }
    };
    let first = repeat * PATTERN;
    let next = first + PATTERN;
    let begins_section = |repeat: u64| repeat.is_multiple_of(SECTION);
    let mut figure = Figure::default();

    let crashes = if stage.cast.stretches().begins_with(first, stage.now) {
        choose(repeat, "crash", STRETCHES) == 0
    } else {
        !is_thin && begins_section(repeat) && choose(repeat, "crash", SECTIONS) == 0
    };
    if crashes {
        figure[0] = Some(stroke(Crash, first, first + 12 * TICK));
    }

    if is_thin {
        return figure;
    }
    let chord = stage.harmony.upcoming();
    let tempo = stage.controls.tempo();
    // Chords start on the first tick of a bar.
    let bar = stage.now.position_at(chord.start, tempo) / Transport::BAR * Transport::BAR;
    let into = if begins_section(repeat + 1) && choose(repeat, "reverse crash", SECTIONS) == 0 {
        Some(next)
    } else {
        let is_led_in = choose(chord.index, "chord with a reverse crash", CHORDS) == 0;
        Some(bar).filter(|&bar| is_led_in && first < bar && bar <= next)
    };
    if let Some(end) = into {
        let (shortest, longest) = SWELL;
        let more = choose(repeat, "swell", (longest - shortest + 1) as u32);
        let beats = shortest + u64::from(more);
        let start = first.max(end - beats * Transport::BEAT);
        figure[1] = Some(stroke(ReverseCrash, start, end));
    }
    figure
}

/// The strokes of the drums in one repeat. If it is thin, only the first of them will be heard.
fn write(repeat: u64, is_thin: bool, controls: MusicalControls<'_>, chance: Chance) -> Figure {
    let choose = |slot, purpose, count| chance.choose(Element::Percussion, slot, purpose, count);
    let bass = bass::rhythm(repeat, controls, chance);
    // Some notes of the bass divide a bar in three. Other strokes would play against that.
    let is_uneven = |bar: u64| {
        let mut notes = bass.clone().filter(|note| note / BAR == bar);
        notes.any(|note| !note.is_multiple_of(EIGHTH))
    };
    let section = repeat / SECTION;
    let pulse = u32::from(controls.pulse().thousandths());
    // Hats need a beat to lie between. At a full pulse, 7 in 10 sections have them.
    let has_hats = choose(section, "hats", 1000) < pulse * 7 / 10;
    let echoes =
        has_hats && choose(repeat / VARIATION, "echoes", 5) < 2 && !is_uneven(0) && !is_uneven(1);
    let pattern = if echoes {
        let count = WITH_ECHOES.len() as u32;
        WITH_ECHOES[choose(repeat / VARIATION, "pattern with echoes", count) as usize]
    } else {
        let patterns = if has_hats { &WITH_HATS[..] } else { &PATTERNS };
        let sparsest = (patterns.len() - CHOICES) * pulse as usize / 1000;
        patterns[sparsest + choose(section, "pattern", CHOICES as u32) as usize]
    };

    // One of its strokes would be left out otherwise. The other one would then be alone.
    let has_tap = !is_thin && bass::is_even(repeat, controls, chance);
    let mut strokes = [None; PATTERN_TICKS];
    for &(start, drum) in pattern {
        strokes[start as usize] = Some(match drum {
            Tap if !has_tap => Brush,
            _ => drum,
        });
    }
    // The low drum and the tap carry the beat. What plays around them may stay away.
    let mut others = pattern
        .iter()
        .rev()
        .filter(|(_, d)| !matches!(d, Thud | Tap));
    if !echoes
        && pattern.len() > 1
        && let Some(&(last, _)) = others.next()
        && choose(repeat / VARIATION, "variation", 5) == 0
    {
        strokes[last as usize] = None;
    }
    // The low drum joins the bass on one of its notes between the beats that both have anyway.
    let has_thud = pattern.iter().any(|&(_, drum)| drum == Thud);
    if has_thud && !echoes && choose(section, "joins the bass", 3) > 0 {
        let between = bass.clone().filter(|note| !note.is_multiple_of(BAR / 2));
        if let Some(note) = between.last() {
            strokes[note as usize] = Some(Thud);
        }
    }

    let first = repeat * PATTERN / TICK;
    let mut figure = Figure::default();
    let strokes = (0..)
        .zip(strokes)
        .filter_map(|(start, drum)| Some((start, drum?)));
    let strokes = strokes.filter(|(start, _)| {
        start % BAR == 0 || !is_uneven(start / BAR) || bass.clone().any(|note| note == *start)
    });
    for (planned, (start, drum)) in figure.iter_mut().zip(strokes) {
        let softest = match drum {
            // The bars begin with the strongest stroke.
            Thud if start % BAR == 0 => 92,
            Thud => 80,
            Tap => 66,
            Brush => 72,
            Hat => 58,
            EchoingHat => 84,
            Crash | ReverseCrash => unreachable!("cymbals have a line of their own"),
        };
        let start = first + start;
        *planned = Some(Planned {
            start: start * TICK,
            end: (start + EIGHTH / 2) * TICK,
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

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;
    use crate::scenes::{Course, Scene};

    /// The strokes of one repeat, in ticks from its first beat.
    type Strokes = Vec<(u64, Drum)>;

    #[test]
    fn drums_and_bass_move_on_together() {
        let controls = Scene::Pulse.controls();
        let controls = controls.musical(Course::Free);
        let chance = Chance::new(1);
        let strokes = |repeat| -> Strokes {
            let strokes = write(repeat, false, controls, chance).into_iter().flatten();
            let drum = |stroke: Planned| match stroke.tone {
                Tone::Drum(drum) => ((stroke.start - repeat * PATTERN) / TICK, drum),
                tone => panic!("{tone:?} is no drum"),
            };
            strokes.map(drum).collect()
        };
        // The strokes also depend on the notes of the bass, which rests now and then.
        let by_bass = |repeats: Vec<u64>| {
            let mut patterns: HashMap<Vec<u64>, Vec<Strokes>> = HashMap::new();
            for repeat in repeats {
                let bass = bass::rhythm(repeat, controls, chance).collect();
                patterns.entry(bass).or_default().push(strokes(repeat));
            }
            patterns.into_values()
        };
        let echoes = |strokes: &Strokes| strokes.iter().any(|&(_, drum)| drum == EchoingHat);
        let mut homes = HashSet::new();
        for section in 0..40 {
            let repeats: Vec<_> = (section * SECTION..(section + 1) * SECTION).collect();
            for four in repeats.chunks(VARIATION as usize) {
                let mut patterns = by_bass(four.to_vec());
                assert!(patterns.all(|same| same.iter().all(|strokes| *strokes == same[0])));
            }
            // A variation is about one stroke. The patterns with echoes come and go.
            for mut same in by_bass(repeats) {
                same.retain(|strokes| !echoes(strokes));
                let Some(home) = same.iter().max_by_key(|strokes| strokes.len()) else {
                    continue;
                };
                let varies_little = |strokes: &Strokes| {
                    let missing = home.iter().filter(|stroke| !strokes.contains(stroke));
                    missing.count() <= 1
                };
                assert!(
                    same.iter().all(varies_little),
                    "section {section}: {same:?}"
                );
                homes.insert(home.clone());
            }
        }
        assert!(homes.len() >= 8, "sections differ: {homes:?}");
    }
}
