//! Bells and leads: occasional figures, one element at a time.

use serde::{Deserialize, Serialize};

use super::{
    echoes::{Echoes, Ringing, RingingNote},
    line::{
        Figure, LONGEST_FIGURE, Line, Moment, Planned, TICK,
        Tone::{Anywhere, Steps},
    },
    stage::Stage,
};
use crate::{
    chance::Chance,
    element::Element,
    event::Velocity,
    harmony::{Pitch, PitchClassSet},
    scenes::Amount,
    time::SampleTime,
    transport::Transport,
};

/// A turn holds at most one figure, and every figure ends within its turn.
const TURN: u64 = 16 * Transport::BEAT;
const TURN_TICKS: u64 = TURN / TICK;
const BEAT_TICKS: u64 = Transport::BEAT / TICK;

/// The leads may take one turn in this many. The others are for the bells.
const LEADS_ONE_IN: u64 = 4;

/// Turns among which figures are spread evenly.
const GROUP: u64 = 4;

/// Rhythms in ticks, each two or four beats long. Rests are negative.
const RHYTHMS: [&[i64]; 14] = [
    &[24],
    &[12, 12],
    &[18, 6],
    &[8, 8, 8],
    &[-12, 12],
    &[12, -12],
    &[48],
    &[36, 12],
    &[24, 24],
    &[16, 16, 16],
    &[18, 18, 12],
    &[24, -12, 12],
    &[-24, 24],
    &[12, 24, 12],
];

/// No rhythm starts later than this in a figure.
const LATEST_RHYTHM: u64 = 96;

/// The last note of a figure lasts at least this long.
const LAST_NOTE: u64 = 36;

/// With a free pulse, a figure starts up to a beat late, and each note up to this many
/// thousandths of a tick more.
const LATENESS: usize = 1500;

/// Steps from note to note, in notes of the chord. Lines tend to fall.
const STEPS: [i8; 8] = [-1, -1, -1, -2, 1, 1, 2, -3];

/// What sets the figures of one element apart.
struct Style {
    element: Element,
    lowest: Pitch,
    highest: Pitch,
    /// Numbers of notes to choose from.
    notes: &'static [usize],
    softest: u8,
}

/// From G4, 392 Hz, to D6, 1175 Hz. Mostly single strikes and pairs.
const BELLS: Style = Style {
    element: Element::Bells,
    lowest: Pitch(67),
    highest: Pitch(86),
    notes: &[1, 1, 1, 2, 2, 2, 3, 4],
    softest: 76,
};

/// From C4, 262 Hz, to G5, 784 Hz. Short phrases.
const LEADS: Style = Style {
    element: Element::Leads,
    lowest: Pitch(60),
    highest: Pitch(79),
    notes: &[3, 4, 5, 6],
    softest: 84,
};

/// The bells, the leads and the turn they are in.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Turns {
    bells: Line,
    leads: Line,
    written: Option<u64>,
}

impl Turns {
    pub(super) fn play(&mut self, stage: &mut Stage<'_>, echoes: &mut Echoes) {
        let turn = stage.now.stretch(TURN);
        if self.written.replace(turn) != Some(turn) {
            echoes.close(stage);
            let figure = |style, plays| {
                if plays {
                    write(style, turn, stage.controls.pulse(), stage.chance)
                } else {
                    Figure::default()
                }
            };
            let leads_play = stage.plays(Element::Leads) && lead_turn(turn, stage);
            let bells_play = !leads_play && has_figure(Element::Bells, turn, stage);
            self.leads.set(figure(&LEADS, leads_play));
            self.bells.set(figure(&BELLS, bells_play));
        }
        for (line, style) in [(&mut self.bells, &BELLS), (&mut self.leads, &LEADS)] {
            if stage.plays(style.element)
                && let Some(start) = line.begins(stage.now)
                && echoes.is_wanted(style.element, turn, stage)
            {
                let figure = ringing(style, line, stage);
                echoes.open(style.element, turn, start, &figure, stage);
            }
            line.play(stage, style.element, |stage, moment| {
                let pitch = pitch(style, stage, moment)?;
                echoes.hear(ringing_note(style, stage, moment, pitch)?);
                Some(pitch)
            });
        }
    }
}

/// Whether the leads take this turn. The bells then rest.
fn lead_turn(turn: u64, stage: &Stage<'_>) -> bool {
    let round = turn / LEADS_ONE_IN;
    let own = stage
        .chance
        .choose(Element::Leads, round, "turn", LEADS_ONE_IN as u32);
    turn % LEADS_ONE_IN == u64::from(own) && has_figure(Element::Leads, round, stage)
}

/// Whether eventfulness lets an element play in one of its turns.
///
/// Every turn has a threshold, spread evenly over each group. More eventfulness therefore adds
/// figures and leaves the others where they are, and no long gap can arise by chance.
fn has_figure(element: Element, turn: u64, stage: &Stage<'_>) -> bool {
    let chance = stage.chance;
    let order = [0, 2, 1, 3][(turn % GROUP) as usize];
    let rank = order ^ chance.choose(element, turn / GROUP, "ranks", GROUP as u32);
    let within = chance.choose(element, turn, "threshold", 1000);
    let threshold = (rank * 1000 + within) / GROUP as u32;
    threshold < u32::from(stage.controls.eventfulness().thousandths())
}

/// The rhythm and contour of the figure in one turn.
fn write(style: &Style, turn: u64, pulse: Amount, chance: Chance) -> Figure {
    let choose = |part: usize, purpose, count: usize| {
        let slot = turn * LONGEST_FIGURE as u64 + part as u64;
        chance.choose(style.element, slot, purpose, count as u32) as usize
    };
    let count = style.notes[choose(0, "notes", style.notes.len())];
    let notes = rhythm(count, |part| RHYTHMS[choose(part, "rhythm", RHYTHMS.len())]);
    let last_end = notes.iter().flatten().map(|(_, end)| end).max();
    let spare_beats = (TURN_TICKS - last_end.unwrap_or(&0)) / BEAT_TICKS;

    let first_beat = choose(0, "beat", spare_beats as usize) as u64;
    let looseness = 1000 - u64::from(pulse.thousandths());
    let late = choose(0, "late", 1000) as u64 * looseness * (Transport::BEAT / 1_000_000);
    let begins = turn * TURN + first_beat * Transport::BEAT + late;

    let mut index = 0;
    notes.map(|note| {
        let (start, end) = note?;
        let late = choose(index, "late note", LATENESS) as u64 * looseness * (TICK / 1_000_000);
        let planned = Planned {
            start: begins + start * TICK + late,
            end: begins + end * TICK,
            velocity: Velocity(style.softest + choose(index, "strength", 25) as u8),
            tone: if index == 0 {
                Anywhere(choose(0, "place", 256) as u8)
            } else {
                Steps(STEPS[choose(index, "step", STEPS.len())])
            },
        };
        index += 1;
        Some(planned)
    })
}

/// Strings rhythms together until there are `count` notes or the figure is long enough. Gives the
/// start and end of each note in ticks.
fn rhythm(
    count: usize,
    choose: impl Fn(usize) -> &'static [i64],
) -> [Option<(u64, u64)>; LONGEST_FIGURE] {
    let mut notes = [None; LONGEST_FIGURE];
    let mut written = 0;
    let mut at = 0;
    let mut part = 0;
    while written < count && at <= LATEST_RHYTHM {
        for value in choose(part) {
            let length = value.unsigned_abs();
            if *value > 0 && written < count {
                notes[written] = Some((at, at + length));
                written += 1;
            }
            // A figure starts with a note, not with a rest.
            if written > 0 {
                at += length;
            }
        }
        part += 1;
    }
    if let Some((start, end)) = &mut notes[written - 1] {
        *end = (*end).max(*start + LAST_NOTE);
    }
    notes
}

/// What the figure of a line that has not begun yet will sound like.
fn ringing(style: &Style, line: &Line, stage: &Stage<'_>) -> Ringing {
    let mut figure = Ringing::default();
    let notes = line.foresee(stage, |stage, moment| pitch(style, stage, moment));
    for (ringing, note) in figure.iter_mut().zip(notes) {
        *ringing = note.and_then(|(moment, pitch)| ringing_note(style, stage, moment, pitch));
    }
    figure
}

fn ringing_note(
    style: &Style,
    stage: &Stage<'_>,
    moment: Moment,
    pitch: Pitch,
) -> Option<RingingNote> {
    Some(RingingNote {
        class: pitch.class(),
        start: moment.start,
        faded: faded(style, stage, moment)?,
    })
}

/// When a note has faded. None if the element does not play.
fn faded(style: &Style, stage: &Stage<'_>, moment: Moment) -> Option<SampleTime> {
    let part = stage.cast.part(style.element)?;
    Some(part.faded(moment.start, moment.end))
}

/// A note of every chord that sounds before the note has faded. None if they share no note.
fn pitch(style: &Style, stage: &Stage<'_>, moment: Moment) -> Option<Pitch> {
    let faded = faded(style, stage, moment)?;
    let tones = stage.harmony.tones_between(moment.start, faded);
    match (moment.tone, moment.previous) {
        (Steps(steps), Some(previous)) => {
            step(style, tones, previous, steps).or_else(|| step(style, tones, previous, -steps))
        }
        (Anywhere(place), _) => anywhere(style, tones, place),
        _ => anywhere(style, tones, 128),
    }
}

/// The notes an element may play, from the lowest.
fn choices(style: &Style, tones: PitchClassSet) -> impl DoubleEndedIterator<Item = Pitch> {
    (style.lowest.0..=style.highest.0)
        .map(Pitch)
        .filter(move |pitch| tones.contains(pitch.class()))
}

fn anywhere(style: &Style, tones: PitchClassSet, place: u8) -> Option<Pitch> {
    let count = choices(style, tones).count();
    choices(style, tones).nth(count * usize::from(place) / 256)
}

/// The note so many notes above or below another one, or as far as the range reaches. None when
/// `from` is at its edge.
fn step(style: &Style, tones: PitchClassSet, from: Pitch, steps: i8) -> Option<Pitch> {
    let distance = usize::from(steps.unsigned_abs());
    if steps > 0 {
        let above = choices(style, tones).filter(|&pitch| pitch > from);
        above.take(distance).last()
    } else {
        let below = choices(style, tones).rev().filter(|&pitch| pitch < from);
        below.take(distance).last()
    }
}

#[cfg(test)]
mod tests {
    use super::{super::plan::Wishes, *};
    use crate::{
        composer::{cast::Cast, plan::Harmony},
        harmony::PitchClass,
        instruments::InstrumentId::{Bronze, SmallGlass},
        scenes::{Course, Scene},
        time::seconds,
    };

    /// Every figure of an element for many turns, with its notes in ticks from the turn's start.
    fn figures(style: &Style, pulse: u16) -> Vec<Vec<(f64, f64, Planned)>> {
        let pulse = Amount::try_from(pulse).expect("a valid amount");
        let figure = |turn| {
            let notes = write(style, turn, pulse, Chance::new(3))
                .into_iter()
                .flatten();
            let ticks = |position| (position - turn * TURN) as f64 / TICK as f64;
            notes
                .map(|note| (ticks(note.start), ticks(note.end), note))
                .collect()
        };
        (0..2000).map(figure).collect()
    }

    #[test]
    fn figures_fill_their_turn_and_never_leave_it() {
        for (style, pulse) in [(&BELLS, 0), (&BELLS, 1000), (&LEADS, 0), (&LEADS, 1000)] {
            let figures = figures(style, pulse);
            let most = *style.notes.iter().max().expect("several choices");
            assert!(
                figures
                    .iter()
                    .all(|figure| (1..=most).contains(&figure.len()))
            );
            assert!(figures.iter().any(|figure| figure.len() == most));
            let notes = || figures.iter().flatten();
            assert!(notes().all(|(start, end, _)| start < end));
            let first = notes().map(|note| note.0).fold(f64::MAX, f64::min);
            let last = notes().map(|note| note.1).fold(0.0, f64::max);
            assert!((0.0..1.0).contains(&first), "{first}");
            assert!((168.0..=192.0).contains(&last), "{last}");
            let strengths = || notes().map(|note| note.2.velocity.0);
            assert_eq!(strengths().min(), Some(style.softest));
            assert_eq!(strengths().max(), Some(style.softest + 24));
        }
    }

    #[test]
    fn pulse_controls_how_late_notes_come() {
        let lateness = |pulse| {
            let figures = figures(&BELLS, pulse).into_iter();
            // The first note of a figure is late together with the others and on its own.
            let first = figures.map(|figure| figure[0].0 % 12.0);
            let (sum, count) = first.fold((0.0, 0), |(sum, count), late| (sum + late, count + 1));
            sum / f64::from(count)
        };
        assert!(lateness(1000) < 1e-6);
        // About half a beat; notes more than a beat late count from the next one.
        assert!((5.0..7.0).contains(&lateness(0)));
        assert!((2.8..4.0).contains(&lateness(500)));
    }

    #[test]
    fn some_figures_have_rests_and_most_lines_fall() {
        let figures = figures(&LEADS, 1000);
        let pairs = || figures.iter().flat_map(|figure| figure.windows(2));
        let rests = pairs().filter(|pair| pair[1].0 - pair[0].1 >= 6.0).count();
        let share = rests as f64 / pairs().count() as f64;
        assert!((0.1..0.35).contains(&share), "{share}");

        let steps = figures
            .iter()
            .flatten()
            .filter_map(|note| match note.2.tone {
                Steps(steps) => Some(i32::from(steps)),
                _ => None,
            });
        let steps: Vec<_> = steps.collect();
        let mean = f64::from(steps.iter().sum::<i32>()) / steps.len() as f64;
        assert!((-0.8..-0.3).contains(&mean), "{mean}");
    }

    #[test]
    fn rhythm_starts_with_a_note_and_holds_the_last_one() {
        let written = |count, rhythms: &'static [&'static [i64]]| {
            let notes = rhythm(count, |part| rhythms[part % rhythms.len()]);
            notes.into_iter().flatten().collect::<Vec<_>>()
        };
        assert_eq!(written(2, &[&[-12, 12], &[18, 6]]), [(0, 12), (12, 48)]);
        assert_eq!(written(2, &[&[12, -12], &[24]]), [(0, 12), (24, 60)]);
        assert_eq!(written(1, &[&[8, 8, 8]]), [(0, 36)]);
        assert_eq!(written(8, &[&[48]]), [(0, 48), (48, 96), (96, 144)]);
    }

    #[test]
    fn bell_that_grows_out_of_another_one_may_ring_as_long_as_that() {
        let mut controls = Scene::Everyday.controls();
        for (element, allowed) in controls.instruments.iter_mut() {
            *allowed = if element == Element::Bells {
                [SmallGlass, Bronze].into_iter().collect()
            } else {
                allowed.iter().take(1).collect()
            };
        }
        let now = Transport::start(controls.tempo);
        let controls = controls.musical(Course::Free);
        let chance = Chance::new(1);
        // The cast counts blocks until the next change, so one in a second is enough.
        let mut cast = Cast::default();
        let start = (0..1_000_000)
            .map(|second| SampleTime(seconds(second)))
            .find(|&time| {
                let mut turns = cast.follow(time, controls, chance).into_iter().flatten();
                turns.any(|turn| turn.gradual && turn.instrument == Bronze)
            });
        let start = start.expect("the bells change");
        let stage = Stage {
            now,
            controls,
            chance,
            harmony: &Harmony::new(now, Wishes::of(controls, now.time()), chance),
            cast: &cast,
            next_note: &mut 0,
            events: &mut Vec::new(),
        };
        let moment = Moment {
            start,
            end: start,
            tone: Anywhere(0),
            previous: None,
        };
        let [glass, bronze] = [SmallGlass, Bronze].map(|id| id.faded(start, start));
        assert!(glass > bronze);
        assert_eq!(faded(&BELLS, &stage, moment), Some(glass));
    }

    #[test]
    fn steps_count_the_notes_of_the_chord() {
        let tones: PitchClassSet = [0, 4, 7].map(|n| PitchClass::C.up(n)).into_iter().collect();
        let from = |pitch, steps| step(&LEADS, tones, Pitch(pitch), steps).map(|pitch| pitch.0);
        assert_eq!(
            [1, 2, 3].map(|steps| from(64, steps)),
            [67, 72, 76].map(Some)
        );
        assert_eq!(
            [-1, -2, -3].map(|steps| from(72, steps)),
            [67, 64, 60].map(Some)
        );
        assert_eq!(from(64, -3), Some(60));
        assert_eq!(from(60, -1), None);
        assert_eq!(from(79, 1), None);
        let place = |place| anywhere(&LEADS, tones, place).map(|pitch| pitch.0);
        assert_eq!([0, 128, 255].map(place), [60, 72, 79].map(Some));
        assert_eq!(anywhere(&LEADS, PitchClassSet::default(), 0), None);
    }
}
