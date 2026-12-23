//! Bells and leads: occasional figures, one element at a time.

use serde::{Deserialize, Serialize};

use super::{
    clock::{BEAT, TICK},
    line::{
        Figure, LONGEST_FIGURE, Line, Moment, Planned,
        Tone::{Anywhere, Steps},
    },
    stage::Stage,
};
use crate::{
    audio::SAMPLE_RATE,
    chance::Chance,
    element::Element,
    event::Velocity,
    harmony::{Pitch, PitchClassSet},
    scenes::Amount,
};

/// A turn holds at most one figure, and every figure ends within its turn.
const TURN: u64 = 16 * BEAT;
const TURN_TICKS: u64 = TURN / TICK;
const BEAT_TICKS: u64 = BEAT / TICK;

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
    pub(super) fn play(&mut self, stage: &mut Stage<'_>) {
        let turn = stage.clock.stretch(TURN);
        if self.written.replace(turn) != Some(turn) {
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
            line.play(stage, style.element, |stage, moment| {
                pitch(style, stage, moment)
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
    let late = choose(0, "late", 1000) as u64 * looseness * (BEAT / 1_000_000);
    let begins = turn * TURN + first_beat * BEAT + late;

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

/// A note of every chord that sounds before the note has faded. None if they share no note.
fn pitch(style: &Style, stage: &Stage<'_>, moment: Moment) -> Option<Pitch> {
    let tail = stage
        .instrument(style.element)?
        .definition()
        .profile
        .release;
    let faded = moment.end + (tail * SAMPLE_RATE as f32) as u64;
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

/// The note so many notes above or below another one.
fn step(style: &Style, tones: PitchClassSet, from: Pitch, steps: i8) -> Option<Pitch> {
    let distance = usize::from(steps.unsigned_abs()) - 1;
    if steps > 0 {
        choices(style, tones)
            .filter(|&pitch| pitch > from)
            .nth(distance)
    } else {
        choices(style, tones)
            .rev()
            .filter(|&pitch| pitch < from)
            .nth(distance)
    }
}
