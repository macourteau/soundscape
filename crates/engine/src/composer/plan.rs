//! The harmonic plan: the chords to come, and when they change.

use serde::{Deserialize, Serialize};

use super::{
    clock::{BAR, Clock, seconds},
    tonality::{Tonality, Whim},
    voicing::{Aim, Voicing},
};
use crate::{
    chance::Chance,
    element::Element,
    harmony::{HarmonicPlan, Mode, PitchClassSet},
    scenes::MusicalControls,
    time::{SampleTime, Tempo},
};

/// Chords that start within this time stay as they are, whatever the listener changes.
const FIXED: u64 = seconds(15);

/// How long a chord lasts.
const CHORD: Span = Span::between(20, 60);

/// How long a chord lasts while the harmony is on its way to a key or mode the listener chose.
const PASSING_CHORD: Span = Span::between(10, 20);

/// Time between two moments at which the key or mode may move by itself.
const TONALITY: Span = Span::between(6 * 60, 12 * 60);

/// A range of durations, in samples.
struct Span {
    shortest: u64,
    longest: u64,
}

impl Span {
    const fn between(shortest: u32, longest: u32) -> Self {
        Self {
            shortest: seconds(shortest),
            longest: seconds(longest),
        }
    }

    fn pick(&self, chance: Chance, slot: u64, purpose: &str) -> u64 {
        let choices = self.longest - self.shortest;
        self.shortest + u64::from(chance.choose(Element::Pads, slot, purpose, choices as u32))
    }
}

/// What the listener asks of the harmony.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Wishes {
    pub(super) home: Tonality,
    pub(super) key_may_change: bool,
    pub(super) mode_may_change: bool,
    /// Chords change on a bar line, so their times depend on the tempo.
    pub(super) tempo: Tempo,
}

impl Wishes {
    pub(super) fn of(controls: MusicalControls<'_>) -> Self {
        Self {
            home: Tonality {
                key: controls.key(),
                mode: controls.mode(),
            },
            key_may_change: controls.key_may_change(),
            mode_may_change: controls.mode_may_change(),
            tempo: controls.tempo(),
        }
    }
}

/// One chord of the plan. It lasts until the next one starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Step {
    /// Counts the chords of the timeline.
    pub(super) index: u64,
    pub(super) start: SampleTime,
    pub(super) voicing: Voicing,
    tonality: Tonality,
    /// Whether the tonality is on its way to the listener's.
    returning: bool,
    /// How often the tonality had an occasion to move by itself.
    occasions: u64,
    /// When the next occasion comes.
    next_occasion: SampleTime,
}

impl Step {
    fn first(start: SampleTime, wishes: Wishes, chance: Chance) -> Self {
        let Tonality { key, mode } = wishes.home;
        let third = match mode {
            Mode::Lydian | Mode::Major | Mode::Mixolydian => key.up(4),
            Mode::Dorian | Mode::Minor | Mode::Phrygian => key.up(3),
        };
        Self {
            index: 0,
            start,
            voicing: Voicing::home(key, third),
            tonality: wishes.home,
            returning: false,
            occasions: 0,
            next_occasion: start + TONALITY.pick(chance, 0, "occasion"),
        }
    }

    /// The chord after this one.
    fn next(&self, clock: Clock, wishes: Wishes, chance: Chance) -> Self {
        let index = self.index + 1;
        let returning = self.is_returning(wishes);
        let start = self.end(returning, clock, wishes, chance);
        let mut next = Self {
            index,
            start,
            returning,
            ..*self
        };
        let move_to = if returning {
            Some(self.tonality.towards(wishes.home))
        } else if start >= self.next_occasion {
            let whim = |purpose, one_in| {
                chance.choose(Element::Pads, self.occasions, purpose, one_in) == 0
            };
            let whim = Whim {
                key: whim("key", 3),
                up: whim("up", 2),
                keep_notes: whim("keep notes", 2),
            };
            let to = self.tonality.wander(whim, wishes);
            if to.is_none() {
                next.finish_occasion(chance);
            }
            to
        } else {
            None
        };

        let draw = chance.draw(Element::Pads, index, "chord");
        let scale = self.tonality.scale();
        let mut aim = Aim {
            key: self.tonality.key,
            scale,
            leaving: PitchClassSet::default(),
        };
        if let Some(to) = move_to {
            // The note that changes must be gone from the chord first. Until it is, the harmony
            // stays where it is and gives the note up.
            aim.leaving = scale.without(to.scale());
            let after = Aim {
                key: to.key,
                scale: scale.common(to.scale()),
                leaving: PitchClassSet::default(),
            };
            if let Some(voicing) = self.voicing.next(after, draw) {
                next.voicing = voicing;
                next.tonality = to;
                next.returning = returning && to != wishes.home;
                if !returning {
                    next.finish_occasion(chance);
                }
                return next;
            }
        }
        if let Some(voicing) = self.voicing.next(aim, draw) {
            next.voicing = voicing;
        }
        next
    }

    /// Whether the tonality still has to go where the listener wants it.
    fn is_returning(&self, wishes: Wishes) -> bool {
        self.returning || !self.tonality.is_allowed(wishes)
    }

    fn finish_occasion(&mut self, chance: Chance) {
        self.occasions += 1;
        self.next_occasion = self.start + TONALITY.pick(chance, self.occasions, "occasion");
    }

    /// When this chord ends: on a bar line, and not in the part of the plan that is fixed.
    fn end(&self, passing: bool, clock: Clock, wishes: Wishes, chance: Chance) -> SampleTime {
        let span = if passing { PASSING_CHORD } else { CHORD };
        // The bar line comes up to one bar later, and a bar lasts at most 8 seconds.
        let bar = BAR.div_ceil(u64::from(wishes.tempo.milli_bpm()));
        let span = Span {
            longest: span.longest - bar,
            ..span
        };
        let earliest = self.start + span.pick(chance, self.index, "chord length");
        let earliest = earliest.max(clock.time + FIXED);
        let bars = clock.position_at(earliest, wishes.tempo).div_ceil(BAR);
        clock.time_of(bars * BAR, wishes.tempo)
    }
}

/// The current chord and those to come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Harmony {
    /// Chords last at least 10 seconds, so three to come always reach beyond the fixed part.
    steps: [Step; 4],
    wishes: Wishes,
}

impl Harmony {
    pub(super) fn new(clock: Clock, wishes: Wishes, chance: Chance) -> Self {
        let mut harmony = Self {
            steps: [Step::first(clock.time, wishes, chance); 4],
            wishes,
        };
        harmony.plan_after(0, clock, chance);
        harmony
    }

    /// Plans again what is not fixed yet, if the listener wants something else than before.
    pub(super) fn follow(&mut self, wishes: Wishes, clock: Clock, chance: Chance) {
        if wishes == self.wishes {
            return;
        }
        let new_home = wishes.home != self.wishes.home;
        self.wishes = wishes;
        let fixed = |step: &Step| step.start <= clock.time + FIXED;
        let last = self.steps.iter().rposition(fixed).unwrap_or(0);
        if new_home {
            self.steps[last].returning = self.steps[last].tonality != wishes.home;
        }
        self.plan_after(last, clock, chance);
    }

    fn plan_after(&mut self, last: usize, clock: Clock, chance: Chance) {
        for index in last + 1..self.steps.len() {
            self.steps[index] = self.steps[index - 1].next(clock, self.wishes, chance);
        }
    }

    /// Makes the next chord the current one, if it starts in this block.
    pub(super) fn advance(&mut self, clock: Clock, chance: Chance) {
        if self.change_in(clock).is_some() {
            self.steps.rotate_left(1);
            self.plan_after(self.steps.len() - 2, clock, chance);
        }
    }

    /// The chord at the start of the block.
    pub(super) const fn current(&self) -> &Step {
        &self.steps[0]
    }

    /// The chord that comes after the current one.
    pub(super) const fn upcoming(&self) -> &Step {
        &self.steps[1]
    }

    /// The chord that starts in this block, if any.
    pub(super) fn change_in(&self, clock: Clock) -> Option<&Step> {
        Some(self.upcoming()).filter(|step| clock.contains(step.start))
    }

    /// The chord at a time from now on.
    pub(super) fn at(&self, time: SampleTime) -> &Step {
        let started = |step: &&Step| step.start <= time;
        self.steps.iter().rfind(started).unwrap_or(&self.steps[0])
    }

    /// The notes that every element may play from one time to another, whatever chord comes.
    pub(super) fn tones_between(&self, from: SampleTime, to: SampleTime) -> PitchClassSet {
        let later = self.steps[1..].iter();
        later
            .filter(|step| from < step.start && step.start < to)
            .fold(self.at(from).voicing.open_tones(), |common, step| {
                common.common(step.voicing.open_tones())
            })
    }

    /// The plan as the other parts of the engine see it, before or after the next change.
    pub(super) fn plan(&self, changed: bool) -> HarmonicPlan {
        let [current, next, after] =
            [0, 1, 2].map(|index| &self.steps[index + usize::from(changed)]);
        HarmonicPlan {
            key: current.tonality.key,
            mode: current.tonality.mode,
            chord: current.voicing.chord(),
            chord_ends: next.start,
            next: next.voicing.chord(),
            next_ends: after.start,
        }
    }
}
