//! Which instrument plays each element, and when another one takes over.

use std::iter::repeat_n;

use serde::{Deserialize, Serialize};

use super::{
    USUAL_TEMPERATURE, bass,
    percussion::Stretches,
    way::{Alike, first_steps, unlike},
};
use crate::{
    audio::BLOCK,
    chance::Chance,
    element::{Element, PerElement},
    instruments::{InstrumentId, InstrumentSet, MORPH},
    scenes::{INSTRUMENTS_LEAVE, MusicalControls, Pull},
    time::{SampleTime, seconds},
};

/// Time in which at most one element changes its instrument, enters or leaves by itself.
const SPACING: u64 = seconds(4 * 60);

/// Time between two changes at the usual temperature, in blocks: from 6:40 to 13:20 minutes. Twice
/// the temperature halves it.
const BETWEEN: (u32, u32) = (blocks(400), blocks(800));

/// How long an instrument that had to go comes back if the listener allows it again, such as by
/// cancelling a scene change. Pads take about as long to change over.
const COMES_BACK: u64 = seconds(60);

/// The elements that change their instrument while they play, in the order in which they leave a
/// moment behind. The percussion gets another kit only when it comes back from a rest, because
/// nothing lies between two drums and a new one would stand out in the middle of a stretch.
const CHANGING: [Element; 7] = [
    Element::Pads,
    Element::Bells,
    Element::Drone,
    Element::Leads,
    Element::Bass,
    Element::TunedNoise,
    Element::Noise,
];

/// How often an instrument is chosen, next to the others that could be. The rarer ones are good to
/// hear now and then, but not as often as the rest.
const fn weight(instrument: InstrumentId) -> usize {
    match instrument {
        InstrumentId::SingingBowl | InstrumentId::Upright => 1,
        _ => 3,
    }
}

const fn blocks(length: u32) -> u32 {
    (seconds(length) / BLOCK as u64) as u32
}

/// The players of all elements.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Cast {
    /// None until the element is first heard.
    parts: PerElement<Option<Part>>,
    heard: PerElement<bool>,
    stretches: Stretches,
    /// When an element last changed its instrument, entered or left, for whatever reason.
    last_change: SampleTime,
    /// How many changes the music has made by itself, and of which element the last one was.
    changes: u32,
    changed: Option<Element>,
    /// Temperature of every block since the last change, added up. Another change is due when it
    /// is high enough.
    warmth: u64,
}

/// The player of one element.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) struct Part {
    pub(super) instrument: InstrumentId,
    /// The instrument that this one has gradually grown out of. Its notes went along.
    grown_from: Option<InstrumentId>,
    /// The instrument that handed over to this one. It may still hold notes.
    previous: Option<InstrumentId>,
    /// The instrument that this one is only a step towards.
    goal: Option<InstrumentId>,
    /// Whether the previous instrument had to go because of the listener.
    was_displaced: bool,
    /// When it took over.
    pub(super) since: SampleTime,
    /// Counts the instruments that the element has had.
    turn: u32,
}

/// Another instrument for an element.
#[derive(Debug, Clone, Copy)]
pub(super) struct Turn {
    pub(super) element: Element,
    pub(super) instrument: InstrumentId,
    pub(super) gradual: bool,
}

impl Part {
    /// The next instrument, which has no goal. Gradually is only possible between instruments that
    /// are alike.
    fn turn_to(&mut self, instrument: InstrumentId, gradual: bool, now: SampleTime) {
        let before = self.instrument;
        *self = Self {
            instrument,
            grown_from: gradual.then_some(before),
            previous: if gradual { None } else { Some(before) },
            goal: None,
            was_displaced: false,
            since: now,
            turn: self.turn + 1,
        };
    }

    /// One of `others` to change to, and the goal that remains after that. The goal is kept until
    /// it is reached or no longer allowed, because the way would lead back and forth if every step
    /// had one of its own. One that no way leads to takes over at once.
    fn step(
        &self,
        others: InstrumentSet,
        chance: Chance,
        element: Element,
        alike: Alike,
    ) -> Option<(InstrumentId, Option<InstrumentId>)> {
        let turn = self.turn + 1;
        let kept = self.goal.filter(|&goal| others.contains(goal));
        let goal = kept.or_else(|| pick(others, chance, element, turn))?;
        let instrument = first_steps(others, self.instrument, goal, alike)
            .and_then(|first| pick_for("first step", first, chance, element, turn))
            .unwrap_or(goal);
        Some((instrument, Some(goal).filter(|&goal| goal != instrument)))
    }

    /// The instrument before this one, if the listener's changes made it go a short while ago.
    fn displaced(&self, now: SampleTime) -> Option<InstrumentId> {
        self.previous
            .filter(|_| self.was_displaced && now - self.since < COMES_BACK)
    }

    /// When a note that is held from `start` to `end` has faded. One that starts while the
    /// instrument still grows out of another one may fade as slowly as there.
    pub(super) fn faded(&self, start: SampleTime, end: SampleTime) -> SampleTime {
        let faded = self.instrument.faded(start, end);
        match self.grown_from {
            Some(before) if start < self.since + MORPH => faded.max(before.faded(start, end)),
            _ => faded,
        }
    }

    /// Whether a note that started on `instrument` sounds on this one.
    pub(super) fn includes(&self, instrument: InstrumentId) -> bool {
        self.instrument == instrument || self.grown_from == Some(instrument)
    }

    /// Whether a note on `instrument` may still finish there. An instrument before the previous
    /// one is silenced.
    pub(super) fn follows(&self, instrument: InstrumentId) -> bool {
        self.previous == Some(instrument)
    }
}

impl Cast {
    /// Who plays an element. None while it is not heard.
    pub(super) fn part(&self, element: Element) -> Option<&Part> {
        self.parts[element].as_ref().filter(|_| self.heard[element])
    }

    /// When the percussion plays.
    pub(super) const fn stretches(&self) -> &Stretches {
        &self.stretches
    }

    /// Decides who plays from the start of a block on. Returns what changes.
    pub(super) fn follow(
        &mut self,
        now: SampleTime,
        controls: MusicalControls<'_>,
        chance: Chance,
    ) -> [Option<Turn>; Element::ALL.len()] {
        self.warmth += u64::from(controls.temperature().thousandths());
        let mut turns = Element::ALL.map(|element| self.settle(element, now, controls, chance));
        if let Some(turn) = self.evolve(now, controls, chance) {
            turns[turn.element as usize] = Some(turn);
        }
        turns
    }

    /// Makes sure that an element is played by an instrument that the listener allows, if it is
    /// to be heard.
    fn settle(
        &mut self,
        element: Element,
        now: SampleTime,
        controls: MusicalControls<'_>,
        chance: Chance,
    ) -> Option<Turn> {
        let suitable = suitable(element, controls);
        let mut heard = controls.is_on(element) && !suitable.is_empty();
        let mut comes_back = false;
        if element == Element::Percussion {
            comes_back = heard && self.stretches.is_resting();
            let may_change = now - self.last_change >= SPACING;
            heard = self.stretches.follow(now, heard, may_change, chance);
            comes_back &= heard;
        }
        if self.heard[element] != heard {
            self.heard[element] = heard;
            self.last_change = now;
        }
        if !heard {
            return None;
        }
        let kits = comes_back.then(|| self.other_kits(now, controls, chance));
        let part = &mut self.parts[element];
        if let (Some(part), Some(kits)) = (part.as_mut(), kits.flatten())
            && let Some(instrument) = pick(kits, chance, element, part.turn + 1)
        {
            part.turn_to(instrument, false, now);
            return Some(Turn {
                element,
                instrument,
                gradual: false,
            });
        }
        let returning = part
            .as_ref()
            .and_then(|part| part.displaced(now))
            .filter(|&id| suitable.contains(id));
        if returning.is_none() && part.is_some_and(|part| suitable.contains(part.instrument)) {
            return None;
        }
        let turn = part.map_or(0, |part| part.turn + 1);
        let instrument = returning.or_else(|| pick(suitable, chance, element, turn))?;
        match part {
            Some(part) => {
                part.turn_to(instrument, false, now);
                part.was_displaced = returning.is_none();
            }
            None => {
                *part = Some(Part {
                    instrument,
                    grown_from: None,
                    previous: None,
                    goal: None,
                    was_displaced: false,
                    since: now,
                    turn,
                });
            }
        }
        self.last_change = now;
        Some(Turn {
            element,
            instrument,
            gradual: false,
        })
    }

    /// Gives one element another instrument when it is time for that. By itself the music goes step
    /// by step, but there is no time for detours on the way to a moment or away from it. The
    /// percussion enters and leaves at its own times, so the others keep clear of those.
    fn evolve(
        &mut self,
        now: SampleTime,
        controls: MusicalControls<'_>,
        chance: Chance,
    ) -> Option<Turn> {
        if now - self.last_change < SPACING || self.stretches.turn_within(now, SPACING) {
            return None;
        }
        let ((element, choices), is_pulled) = match controls.course().pull(now, INSTRUMENTS_LEAVE) {
            Pull::Towards(moment) => (self.astray(controls, moment.instruments)?, true),
            Pull::Away(moment) if let Some(turn) = self.stale(controls, moment.instruments) => {
                (turn, true)
            }
            _ if self.warmth >= self.due(chance) => (self.any(controls, chance)?, false),
            _ => return None,
        };

        let part = self.parts[element].as_mut()?;
        let (instrument, goal) = if is_pulled {
            (pick(choices, chance, element, part.turn + 1)?, None)
        } else {
            part.step(choices, chance, element, InstrumentId::leads_to)?
        };
        let gradual = instrument.resembles(part.instrument);
        part.turn_to(instrument, gradual, now);
        part.goal = goal;
        self.last_change = now;
        self.changes += 1;
        self.changed = Some(element);
        self.warmth = 0;
        Some(Turn {
            element,
            instrument,
            gradual,
        })
    }

    /// The kits to choose from for a stretch that begins after a rest, if it gets another one. That
    /// is no change of its own, because the percussion enters anyway. Near a moment it gets that of
    /// the moment, and away from it another one. Otherwise the temperature decides how often it
    /// happens: mostly at the usual one, and never at zero.
    fn other_kits(
        &self,
        now: SampleTime,
        controls: MusicalControls<'_>,
        chance: Chance,
    ) -> Option<InstrumentSet> {
        let part = self.part(Element::Percussion)?;
        let others = self.others(Element::Percussion, controls)?;
        let kits = match controls.course().pull(now, INSTRUMENTS_LEAVE) {
            Pull::Towards(moment) => others.common(moment.instruments),
            Pull::Away(moment) if moment.instruments.contains(part.instrument) => others,
            _ => {
                let slot = part.turn.into();
                let draw = chance.choose(Element::Percussion, slot, "another kit", 1000);
                if draw >= 2 * u32::from(controls.temperature().thousandths()) {
                    return None;
                }
                others
            }
        };
        (!kits.is_empty()).then_some(kits)
    }

    /// The other instruments that an element may change to, if it is heard.
    fn others(&self, element: Element, controls: MusicalControls<'_>) -> Option<InstrumentSet> {
        let part = self.part(element)?;
        let others = suitable(element, controls).without(part.instrument);
        (!others.is_empty()).then_some(others)
    }

    /// An element that no longer has its instrument of a moment, and that instrument. A moment has
    /// one for each element.
    fn astray(
        &self,
        controls: MusicalControls<'_>,
        then: InstrumentSet,
    ) -> Option<(Element, InstrumentSet)> {
        CHANGING.into_iter().find_map(|element| {
            let theirs = self.others(element, controls)?.common(then);
            (!theirs.is_empty()).then_some((element, theirs))
        })
    }

    /// An element that still has its instrument of a moment, and its others, without those that it
    /// leads to if there are any more. The elements that make the most difference come first.
    fn stale(
        &self,
        controls: MusicalControls<'_>,
        then: InstrumentSet,
    ) -> Option<(Element, InstrumentSet)> {
        CHANGING.into_iter().find_map(|element| {
            let current = self.part(element)?.instrument;
            if !then.contains(current) {
                return None;
            }
            let others = self.others(element, controls)?;
            Some((element, unlike(others, current, InstrumentId::leads_to)))
        })
    }

    /// Any element that changes while it plays, but not the same one twice in a row unless no other
    /// can change.
    fn any(
        &self,
        controls: MusicalControls<'_>,
        chance: Chance,
    ) -> Option<(Element, InstrumentSet)> {
        let can_change = |but: Option<Element>| {
            CHANGING
                .into_iter()
                .filter(move |&element| Some(element) != but)
                .filter_map(|element| Some((element, self.others(element, controls)?)))
        };
        let but = self
            .changed
            .filter(|_| can_change(self.changed).next().is_some());
        let count = can_change(but).count() as u32;
        let slot = u64::from(self.changes);
        let index = chance.choose(Element::Noise, slot, "element that changes", count);
        can_change(but).nth(index as usize)
    }

    /// The warmth at which the next change comes.
    fn due(&self, chance: Chance) -> u64 {
        let (shortest, longest) = BETWEEN;
        let slot = u64::from(self.changes);
        let more = chance.choose(Element::Noise, slot, "next change", longest - shortest);
        u64::from(USUAL_TEMPERATURE) * u64::from(shortest + more)
    }
}

fn pick(from: InstrumentSet, chance: Chance, element: Element, turn: u32) -> Option<InstrumentId> {
    pick_for("instrument", from, chance, element, turn)
}

/// One of some instruments, each as often as its [`weight`] says. Where all weigh the same, the
/// choice is even.
fn pick_for(
    purpose: &str,
    from: InstrumentSet,
    chance: Chance,
    element: Element,
    turn: u32,
) -> Option<InstrumentId> {
    let lots = || from.iter().flat_map(|id| repeat_n(id, weight(id)));
    let index = chance.choose(element, turn.into(), purpose, lots().count() as u32);
    lots().nth(index as usize)
}

/// The instruments that may play an element now. A bass should suit its style, but any allowed one
/// is better than none.
fn suitable(element: Element, controls: MusicalControls<'_>) -> InstrumentSet {
    let allowed = controls.instruments(element);
    if element != Element::Bass {
        return allowed;
    }
    let style = controls.bass_style();
    let suiting: InstrumentSet = allowed
        .iter()
        .filter(|&id| bass::suits(id, style))
        .collect();
    if suiting.is_empty() { allowed } else { suiting }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenes::{Course, Scene};

    /// The rarer instruments: a third as common as the others.
    const RARE: [InstrumentId; 2] = [InstrumentId::Upright, InstrumentId::SingingBowl];

    const fn part(instrument: InstrumentId) -> Part {
        Part {
            instrument,
            grown_from: None,
            previous: None,
            goal: None,
            was_displaced: false,
            since: SampleTime(0),
            turn: 0,
        }
    }

    #[test]
    fn goal_is_kept_until_it_is_reached_or_no_longer_allowed() {
        // Four instruments in a row in which each one resembles its neighbours.
        let apart = |a: InstrumentId, b: InstrumentId| (a as u8).abs_diff(b as u8);
        let row: InstrumentSet = InstrumentId::ALL[..4].iter().copied().collect();
        let after = |mut part: Part, allowed: InstrumentSet| {
            let others = allowed.without(part.instrument);
            let alike: Alike = |a, b| (a as u8).abs_diff(b as u8) <= 1;
            let step = part.step(others, Chance::new(1), Element::Pads, alike);
            let (instrument, goal) = step.expect("there are others");
            part.turn_to(instrument, true, SampleTime(0));
            part.goal = goal;
            part
        };
        let mut part = part(InstrumentId::ALL[0]);
        let mut kept = 0;
        for _ in 0..100 {
            let next = after(part, row);
            if let Some(goal) = part.goal {
                assert_eq!(
                    apart(next.instrument, goal) + 1,
                    apart(part.instrument, goal)
                );
                assert_eq!(next.goal.unwrap_or(next.instrument), goal);
                let other = after(part, row.without(goal));
                assert!(other.instrument != goal && other.goal != Some(goal));
                kept += 1;
            }
            part = next;
        }
        assert!(kept > 20, "{kept}");
    }

    #[test]
    fn distant_instrument_is_reached_in_up_to_three_steps() {
        // Four in a row, of which each one leads to its neighbours only.
        use InstrumentId::{GlidingSine, LongPluck, SinePluck, SoftPluck};
        let mut controls = Scene::Everyday.controls();
        for (element, allowed) in controls.instruments.iter_mut() {
            *allowed = if element == Element::Leads {
                [SoftPluck, LongPluck, SinePluck, GlidingSine]
                    .into_iter()
                    .collect()
            } else {
                allowed.iter().take(1).collect()
            };
        }
        let controls = controls.musical(Course::Free);
        let mut distant = 0;
        for chance in (0..50).map(Chance::new) {
            let mut cast = Cast::default();
            cast.follow(SampleTime(0), controls, chance);
            // The goal, and how many steps have been made towards it.
            let mut way = None;
            for change in 1..=20 {
                // It is warm enough for a change whenever there may be one.
                cast.warmth = u64::MAX;
                let turn = cast.evolve(SampleTime(change * SPACING), controls, chance);
                let Some(turn) = turn else { continue };
                let part = cast.part(Element::Leads).expect("the leads are on");
                let (goal, steps) = way.unwrap_or((part.goal.unwrap_or(turn.instrument), 0));
                way = (turn.instrument != goal).then_some((goal, steps + 1));
                distant += u32::from(steps > 0 && way.is_none());
                assert!(steps + 1 < 3 || way.is_none(), "{goal:?} is not reached");
            }
        }
        println!("{distant} were reached by way of others");
        assert!(distant > 100, "{distant}");
    }

    #[test]
    fn rarer_instruments_come_up_about_a_third_as_often() {
        const SEEDS: u32 = 4000;
        let mut met = InstrumentSet::default();
        for scene in Scene::ALL {
            let controls = scene.controls();
            let on = CHANGING
                .into_iter()
                .filter(|&element| controls.levels[element].is_on());
            for element in on {
                let allowed = suitable(element, controls.musical(Course::Free));
                let is_rare = |id: &InstrumentId| RARE.contains(id);
                let rare = allowed.iter().filter(is_rare).count() as u32;
                let usual = allowed.iter().count() as u32 - rare;
                if rare == 0 || usual == 0 {
                    continue;
                }
                met = met.iter().chain(allowed.iter().filter(is_rare)).collect();
                // At the start of a piece, and after four changes of the element, some hours later.
                let mut counts = [0; 2];
                for chance in (0..SEEDS).map(Chance::new) {
                    let first = pick(allowed, chance, element, 0).expect("some are allowed");
                    let mut part = part(first);
                    counts[0] += u32::from(is_rare(&part.instrument));
                    for _ in 0..4 {
                        let others = allowed.without(part.instrument);
                        let step = part.step(others, chance, element, InstrumentId::leads_to);
                        let (instrument, goal) = step.expect("there are others");
                        part.turn_to(instrument, false, SampleTime(0));
                        part.goal = goal;
                    }
                    counts[1] += u32::from(is_rare(&part.instrument));
                }
                let [first, later] = counts.map(|count| {
                    let each = |count, kinds| f64::from(count) / f64::from(kinds);
                    each(count, rare) / each(SEEDS - count, usual)
                });
                println!("{scene:?}, {element:?}: {first:.2} at first, {later:.2} later");
                assert!((0.25..0.4).contains(&first), "{scene:?}, {element:?}");
                // The one that has just played is not among the next ones, which favours the rare.
                // Those that lie on the way to others come up more often. One rare instrument next to
                // two usual ones comes up half as often as each of them.
                assert!((0.2..0.55).contains(&later), "{scene:?}, {element:?}");
            }
        }
        assert_eq!(met, RARE.into_iter().collect(), "all are in some scene");
    }

    #[test]
    fn rarer_instruments_play_for_less_than_a_quarter_of_the_time() {
        // An element never keeps the instrument it has, so with few others a rare one comes back
        // soon.
        const SEEDS: u32 = 1000;
        const TURNS: u32 = 8;
        let mut met = InstrumentSet::default();
        for scene in Scene::ALL {
            let controls = scene.controls();
            for element in CHANGING {
                let allowed = suitable(element, controls.musical(Course::Free));
                let rare = RARE.into_iter().filter(|&id| allowed.contains(id));
                let rare: Vec<_> = rare.collect();
                if !controls.levels[element].is_on() || rare.is_empty() {
                    continue;
                }
                let mut turns = [0; InstrumentId::ALL.len()];
                for chance in (0..SEEDS).map(Chance::new) {
                    let first = pick(allowed, chance, element, 0).expect("some are allowed");
                    let mut part = part(first);
                    for _ in 0..TURNS {
                        turns[part.instrument as usize] += 1;
                        let others = allowed.without(part.instrument);
                        let step = part.step(others, chance, element, InstrumentId::leads_to);
                        let (instrument, goal) = step.expect("there are others");
                        part.turn_to(instrument, false, SampleTime(0));
                        part.goal = goal;
                    }
                }
                for rare in rare {
                    let share = f64::from(turns[rare as usize]) / f64::from(SEEDS * TURNS);
                    println!("{scene:?}, {rare:?}: {share:.2}");
                    assert!(share < 0.25, "{scene:?}, {rare:?}: {share:.2}");
                    met = met.iter().chain([rare]).collect();
                }
            }
        }
        assert_eq!(met, RARE.into_iter().collect(), "all are in some scene");
    }

    #[test]
    fn choice_among_equally_common_instruments_is_even() {
        let every = InstrumentSet::all_for(Element::TunedNoise);
        let count = every.iter().count() as u32;
        for chance in (0..1000).map(Chance::new) {
            let index = chance.choose(Element::TunedNoise, 0, "instrument", count);
            let picked = pick(every, chance, Element::TunedNoise, 0);
            assert_eq!(picked, every.iter().nth(index as usize));
        }
    }

    #[test]
    fn note_struck_during_a_morph_may_ring_as_long_as_before() {
        use InstrumentId::{Bronze, SmallGlass};
        let mut part = part(SmallGlass);
        let start = SampleTime(seconds(1000));
        part.turn_to(Bronze, true, start);
        let faded = |part: &Part, start| part.faded(start, start);
        let [glass, bronze] = [SmallGlass, Bronze].map(|id| id.faded(start, start));
        assert!(glass > bronze);
        assert_eq!(faded(&part, start), glass);
        let over = start + MORPH;
        assert_eq!(faded(&part, over), Bronze.faded(over, over));
        part.turn_to(SmallGlass, true, over);
        assert_eq!(faded(&part, over), SmallGlass.faded(over, over));
    }
}
