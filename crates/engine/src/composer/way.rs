//! The ways from one instrument to another through others that resemble each other.

use crate::instruments::{InstrumentId, InstrumentSet};

/// Most steps on a way. An element changes its instrument about once an hour, so a longer way would
/// only exist on paper.
const STEPS: usize = 3;

/// Whether one instrument can turn into another. Outside of tests this is
/// [`InstrumentId::resembles`]. They need longer ways than there are between real instruments.
pub(super) type Alike = fn(InstrumentId, InstrumentId) -> bool;

/// The instruments to turn into first on a shortest way to `goal` that uses only what is `allowed`.
/// None if the goal is too far away or out of reach.
pub(super) fn first_steps(
    allowed: InstrumentSet,
    from: InstrumentId,
    goal: InstrumentId,
    alike: Alike,
) -> Option<InstrumentSet> {
    let near = |reached: InstrumentSet| -> InstrumentSet {
        let is_near = |&id: &InstrumentId| reached.iter().any(|other| alike(id, other));
        allowed.iter().filter(is_near).collect()
    };
    let first = near([from].into_iter().collect());
    let mut reached: InstrumentSet = [goal].into_iter().collect();
    for _ in 0..STEPS {
        let met = first.common(reached);
        if !met.is_empty() {
            return Some(met);
        }
        reached = near(reached);
    }
    None
}

/// Those of `others` that `from` cannot turn into, or all if it can turn into every one.
pub(super) fn unlike(others: InstrumentSet, from: InstrumentId, alike: Alike) -> InstrumentSet {
    let unlike: InstrumentSet = others.iter().filter(|&id| !alike(id, from)).collect();
    if unlike.is_empty() { others } else { unlike }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{composer::bass, element::Element, scenes::BassStyle};

    /// Instruments by their place in a row in which each one resembles its neighbours.
    fn row<const N: usize>(places: [usize; N]) -> InstrumentSet {
        places
            .map(|place| InstrumentId::ALL[place])
            .into_iter()
            .collect()
    }

    const NEIGHBOURS: Alike = |a, b| (a as u8).abs_diff(b as u8) <= 1;

    #[test]
    fn way_is_short_and_uses_only_what_is_allowed() {
        let first = |allowed, from: usize, goal: usize| {
            let [from, goal] = [from, goal].map(|place| InstrumentId::ALL[place]);
            first_steps(allowed, from, goal, NEIGHBOURS)
        };
        let all = row([0, 1, 2, 3, 4]);
        assert_eq!(first(all, 3, 0), Some(row([2])));
        assert_eq!(first(all, 3, 4), Some(row([4])));
        assert_eq!(first(all, 4, 0), None, "too far");
        assert_eq!(first(row([0, 2, 3, 4]), 3, 0), None, "a gap");
    }

    #[test]
    fn unlike_instruments_are_preferred_where_there_are_any() {
        let from = |others| unlike(others, InstrumentId::ALL[1], NEIGHBOURS);
        assert_eq!(from(row([0, 2, 3])), row([3]));
        assert_eq!(from(row([0, 2])), row([0, 2]));
    }

    /// The least share of the pairs of an element of which the first instrument can turn into the
    /// second, as a mean over the elements. It is a floor to raise and not good enough: from 0.8 on,
    /// most changes that the music makes by itself are gradual. Leads and basses need instruments
    /// that lie between those of different methods.
    const FLOOR: f64 = 0.66;

    /// Run with `--nocapture` to see the figures.
    #[test]
    fn most_instruments_can_turn_into_others_of_their_element() {
        use Element::{Bass, Bells, Drone, Leads, Noise, Pads, TunedNoise};
        // Kits never turn into each other, and a bass changes only within its style.
        let basses = [BassStyle::Long, BassStyle::Plucked].map(|style| {
            let every = InstrumentSet::all_for(Bass).iter();
            let suiting = every.filter(|&id| bass::suits(id, style));
            (Bass, suiting.collect())
        });
        let others = [Noise, TunedNoise, Drone, Pads, Bells, Leads]
            .map(|element| (element, InstrumentSet::all_for(element)));
        let mut shares = Vec::new();
        let mut scattered = Vec::new();
        for (element, group) in others.into_iter().chain(basses) {
            let ids: Vec<_> = group.iter().collect();
            if ids.len() < 2 {
                continue;
            }
            let share = |connects: &dyn Fn(InstrumentId, InstrumentId) -> bool| {
                let pairs = ids.iter().flat_map(|&a| ids.iter().map(move |&b| (a, b)));
                let connected = pairs.filter(|&(a, b)| a != b && connects(a, b)).count();
                connected as f64 / (ids.len() * (ids.len() - 1)) as f64
            };
            let reaches = |from, to| {
                let first = first_steps(group.without(from), from, to, InstrumentId::resembles);
                first.is_some()
            };
            let is_outsider = |&to: &InstrumentId| !ids.iter().any(|&a| a != to && reaches(a, to));
            let outsiders: Vec<_> = ids.iter().copied().filter(is_outsider).collect();
            let [direct, all] = [share(&InstrumentId::resembles), share(&reaches)];
            println!("{ids:?}: {direct:.2} in one step, {all:.2} in {STEPS}, not {outsiders:?}");
            shares.push(all);
            if outsiders.len() > 1 {
                scattered.push(element);
            }
        }
        let mean = shares.iter().sum::<f64>() / shares.len() as f64;
        println!("mean: {mean:.2}");
        assert!(mean >= FLOOR, "{mean}");
        // An average could hide an element that has fallen apart. The leads have.
        assert_eq!(
            scattered,
            [Leads],
            "with more than one that no other reaches"
        );
    }
}
