//! The harmonic plan: the chords to come, and when they change.

use serde::{Deserialize, Serialize};

use super::{
    USUAL_TEMPERATURE,
    tonality::{Tonality, Whim},
    voicing::{Aim, Voicing},
};
use crate::{
    chance::Chance,
    element::Element,
    harmony::{HarmonicPlan, PitchClassSet},
    scenes::{HARMONY_LEAVES, MusicalControls, Pull},
    time::{SampleTime, Tempo, seconds},
    transport::Transport,
};

/// Chords that start within this time stay as they are, whatever the listener changes.
const FIXED: u64 = seconds(15);

/// How long a chord lasts at the usual temperature.
const CHORD: Span = Span::between(20, 60);

/// How long a chord lasts at the lowest and at the highest temperature.
const COLD_CHORD: Span = Span::between(40, 60);
const HOT_CHORD: Span = Span::between(10, 30);

/// How long a chord lasts while the harmony is on its way to somewhere else.
const PASSING_CHORD: Span = Span::between(10, 20);

/// How many chords the harmony thinks through when a note has to go. With fewer, the note is now and
/// then shut in between its neighbours for minutes.
const FORESEEN: usize = 4;

/// Time between two moments at which the key or mode may move by itself, at the usual temperature.
/// Twice the temperature halves it.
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

    /// The way from this span to another one, after `part` of `whole` steps.
    const fn towards(&self, other: &Self, part: u16, whole: u16) -> Self {
        const fn between(from: u64, to: u64, part: u16, whole: u16) -> u64 {
            (from * (whole - part) as u64 + to * part as u64) / whole as u64
        }
        Self {
            shortest: between(self.shortest, other.shortest, part, whole),
            longest: between(self.longest, other.longest, part, whole),
        }
    }

    /// How long a chord lasts at a temperature.
    const fn of_chord(temperature: u16) -> Self {
        const HOTTEST: u16 = 1000;
        if temperature <= USUAL_TEMPERATURE {
            COLD_CHORD.towards(&CHORD, temperature, USUAL_TEMPERATURE)
        } else {
            let hotter = temperature - USUAL_TEMPERATURE;
            CHORD.towards(&HOT_CHORD, hotter, HOTTEST - USUAL_TEMPERATURE)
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
    /// In thousandths, but only in steps of [`TEMPERATURE_STEP`].
    pub(super) temperature: u16,
    /// The moment to be near to or far from.
    pub(super) pull: Pull,
}

/// The plan is made again when the temperature has moved by this much, not with every thousandth
/// of a slow glide.
const TEMPERATURE_STEP: u16 = 60;

impl Wishes {
    pub(super) fn of(controls: MusicalControls<'_>, now: SampleTime) -> Self {
        let steps =
            (controls.temperature().thousandths() + TEMPERATURE_STEP / 2) / TEMPERATURE_STEP;
        Self {
            home: Tonality {
                key: controls.key(),
                mode: controls.mode(),
            },
            key_may_change: controls.key_may_change(),
            mode_may_change: controls.mode_may_change(),
            tempo: controls.tempo(),
            temperature: (steps * TEMPERATURE_STEP).min(1000),
            pull: controls.course().pull(now, HARMONY_LEAVES),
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
    /// Temperature of every sample since the last occasion, added up. The next one comes when it
    /// is high enough.
    warmth: u64,
}

impl Step {
    fn first(start: SampleTime, wishes: Wishes) -> Self {
        Self {
            index: 0,
            start,
            voicing: Voicing::home(wishes.home.key, wishes.home.scale()),
            tonality: wishes.home,
            returning: false,
            occasions: 0,
            warmth: 0,
        }
    }

    /// The chord after this one.
    fn next(&self, now: Transport, wishes: Wishes, chance: Chance) -> Self {
        let index = self.index + 1;
        let returning = self.is_returning(wishes);
        let destination = if returning {
            Some(wishes.home)
        } else {
            self.remembered(wishes)
        };
        let leaving = matches!(wishes.pull, Pull::Away(_));
        let start = self.end(destination.is_some() || leaving, now, wishes, chance);
        let mut next = Self {
            index,
            start,
            warmth: self.warmth + (start - self.start) * u64::from(wishes.temperature),
            ..*self
        };
        let move_to = if let Some(destination) = destination {
            Some(self.tonality.towards(destination))
        } else if next.has_occasion(wishes, chance) {
            let to = self.tonality.wander(self.whim(chance), wishes);
            if to.is_none() {
                next.finish_occasion();
            }
            to
        } else {
            None
        };

        let draw = chance.draw(Element::Pads, index, "chord");
        let scale = self.tonality.scale();
        let aim = Aim {
            key: self.tonality.key,
            scale,
            leaving: PitchClassSet::default(),
            close: false,
            pull: match wishes.pull {
                // The chord waits until its scale is there. If the listener has chosen another key
                // since, it never is.
                Pull::Towards(moment) if !moment.chord.tones.without(scale).is_empty() => {
                    Pull::None
                }
                Pull::Towards(_) if destination.is_some() => Pull::None,
                pull => pull,
            },
        };
        let Some(to) = move_to else {
            next.voicing = self.voicing.next(aim, draw).unwrap_or(self.voicing);
            return next;
        };
        // The note that changes must be gone from the chord first. Until it is, the harmony stays
        // where it is and gives the note up.
        let staying = Aim {
            leaving: scale.without(to.scale()),
            ..aim
        };
        // The first half are chords that stay, the second half the moves to the destination.
        let mut way = [staying; 2 * FORESEEN];
        let mut at = self.tonality;
        let mut towards = to;
        for step in &mut way[FORESEEN..] {
            *step = Aim {
                key: towards.key,
                scale: at.scale().common(towards.scale()),
                close: destination.is_some(),
                ..aim
            };
            at = towards;
            towards = at.towards(destination.unwrap_or(to));
        }
        // As few chords as possible stay. That counts for the chords after this one too, or the
        // next note to go could be stuck for minutes.
        let found = (0..=FORESEEN).find_map(|stays| {
            let chords = &way[FORESEEN - stays..][..FORESEEN];
            let voicing = self.voicing.next_towards(chords[0], &chords[1..], draw)?;
            Some((voicing, stays == 0))
        });
        if let Some((voicing, moves)) = found {
            next.voicing = voicing;
            if moves {
                next.tonality = to;
                next.returning = returning && to != wishes.home;
                if destination.is_none() {
                    next.finish_occasion();
                }
            }
        }
        next
    }

    fn whim(&self, chance: Chance) -> Whim {
        let one_in =
            |count, purpose| chance.choose(Element::Pads, self.occasions, purpose, count) == 0;
        Whim {
            key: one_in(3, "key"),
            up: one_in(2, "up"),
            keep_notes: one_in(2, "keep notes"),
        }
    }

    /// Whether the tonality still has to go where the listener wants it.
    fn is_returning(&self, wishes: Wishes) -> bool {
        self.returning || !self.tonality.is_allowed(wishes)
    }

    /// The tonality of the moment that the listener wants to stay near, if the harmony has left it
    /// and may go back.
    fn remembered(&self, wishes: Wishes) -> Option<Tonality> {
        let Pull::Towards(moment) = wishes.pull else {
            return None;
        };
        let then = Tonality::of(moment);
        (then != self.tonality && then.is_allowed(wishes)).then_some(then)
    }

    /// Whether the tonality may move by itself with this chord.
    fn has_occasion(&self, wishes: Wishes, chance: Chance) -> bool {
        match wishes.pull {
            Pull::Towards(_) => false,
            Pull::Away(moment) if self.tonality == Tonality::of(moment) => true,
            _ => {
                let time = TONALITY.pick(chance, self.occasions, "occasion");
                self.warmth >= time * u64::from(USUAL_TEMPERATURE)
            }
        }
    }

    const fn finish_occasion(&mut self) {
        self.occasions += 1;
        self.warmth = 0;
    }

    /// When this chord ends: on a bar line, and not in the part of the plan that is fixed.
    fn end(&self, passing: bool, now: Transport, wishes: Wishes, chance: Chance) -> SampleTime {
        let span = if passing {
            PASSING_CHORD
        } else {
            Span::of_chord(wishes.temperature)
        };
        // The bar line comes up to one bar later, and a bar lasts at most 8 seconds.
        let bar = Transport::BAR.div_ceil(u64::from(wishes.tempo.milli_bpm()));
        let span = Span {
            longest: span.longest - bar,
            ..span
        };
        let earliest = self.start + span.pick(chance, self.index, "chord length");
        let earliest = earliest.max(now.time() + FIXED);
        let bars = now
            .position_at(earliest, wishes.tempo)
            .div_ceil(Transport::BAR);
        now.time_of(bars * Transport::BAR, wishes.tempo)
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
    pub(super) fn new(now: Transport, wishes: Wishes, chance: Chance) -> Self {
        let mut harmony = Self {
            steps: [Step::first(now.time(), wishes); 4],
            wishes,
        };
        harmony.plan_after(0, now, chance);
        harmony
    }

    /// Plans again what is not fixed yet, if the listener wants something else than before.
    pub(super) fn follow(&mut self, wishes: Wishes, now: Transport, chance: Chance) {
        if wishes == self.wishes {
            return;
        }
        let new_home = wishes.home != self.wishes.home;
        self.wishes = wishes;
        let fixed = |step: &Step| step.start <= now.time() + FIXED;
        let last = self.steps.iter().rposition(fixed).unwrap_or(0);
        if new_home {
            self.steps[last].returning = self.steps[last].tonality != wishes.home;
        }
        self.plan_after(last, now, chance);
    }

    fn plan_after(&mut self, last: usize, now: Transport, chance: Chance) {
        for index in last + 1..self.steps.len() {
            self.steps[index] = self.steps[index - 1].next(now, self.wishes, chance);
        }
    }

    /// Makes the next chord the current one, if it starts in this block.
    pub(super) fn advance(&mut self, now: Transport, chance: Chance) {
        if self.change_in(now).is_some() {
            self.steps.rotate_left(1);
            self.plan_after(self.steps.len() - 2, now, chance);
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
    pub(super) fn change_in(&self, now: Transport) -> Option<&Step> {
        Some(self.upcoming()).filter(|step| now.contains(step.start))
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

    /// Until when it is known which chords sound. How long the last one lasts is still open.
    pub(super) const fn known_until(&self) -> SampleTime {
        self.steps[self.steps.len() - 1].start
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        harmony::{Mode, PitchClass},
        instruments::InstrumentSet,
        scenes::Moment,
    };

    /// The harmony of one seed, from chord to chord.
    #[derive(Clone, Copy)]
    struct Music {
        chance: Chance,
        wishes: Wishes,
        now: Transport,
        harmony: Harmony,
    }

    impl Music {
        fn new(seed: u32, temperature: u16) -> Self {
            let chance = Chance::new(seed);
            let wishes = Wishes {
                home: Tonality {
                    key: PitchClass::D.up((seed % 12) as u8),
                    mode: Mode::ALL[seed as usize / 12 % Mode::ALL.len()],
                },
                key_may_change: true,
                mode_may_change: true,
                tempo: Tempo::from_bpm(60),
                temperature,
                pull: Pull::None,
            };
            let now = Transport::start(wishes.tempo);
            Self {
                chance,
                wishes,
                now,
                harmony: Harmony::new(now, wishes, chance),
            }
        }

        fn play_chord(&mut self) {
            self.now = self.now.at(self.harmony.upcoming().start);
            self.harmony.advance(self.now, self.chance);
        }
    }

    #[test]
    fn harmony_is_back_at_its_moment_within_two_minutes() {
        for seed in 0..200 {
            let mut music = Music::new(seed, 1000);
            for round in 0..20 {
                let then = *music.harmony.current();
                let moment = Moment {
                    time: music.now.time(),
                    key: then.tonality.key,
                    mode: then.tonality.mode,
                    chord: then.voicing.chord(),
                    instruments: InstrumentSet::default(),
                };
                for _ in 0..30 + round {
                    music.play_chord();
                }
                let mut back = music;
                back.wishes.temperature = 60;
                back.wishes.pull = Pull::Towards(moment);
                back.harmony.follow(back.wishes, back.now, back.chance);
                while back.harmony.current().tonality != then.tonality {
                    back.play_chord();
                    // Here and not at the end, because a harmony that is stuck never gets there.
                    let taken = back.now.time() - music.now.time();
                    assert!(taken < seconds(120), "seed {seed}, round {round}");
                }
            }
        }
    }

    #[test]
    fn harmony_that_is_to_move_by_itself_does_so_within_three_minutes() {
        let mut longest = 0;
        for seed in 0..100 {
            let mut music = Music::new(seed, USUAL_TEMPERATURE);
            let mut due = None;
            while music.now.time() < SampleTime(seconds(6 * 3600)) {
                music.play_chord();
                let step = music.harmony.steps[3];
                if step.has_occasion(music.wishes, music.chance) {
                    due = due.or(Some(step.start));
                } else if let Some(due) = due.take() {
                    longest = longest.max(step.start - due);
                }
            }
        }
        assert!(longest < seconds(180), "{} s", longest / seconds(1));
    }
}
