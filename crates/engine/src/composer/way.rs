//! The ways from one instrument to another through others that lie between them.

use crate::instruments::{InstrumentId, InstrumentSet};

/// Most steps on a way. An element changes its instrument about once an hour, so a longer way would
/// only exist on paper.
const STEPS: usize = 3;

/// Whether the change from one instrument to another is a small one. Outside of tests this is
/// [`InstrumentId::leads_to`]. They need longer ways than there are between real instruments.
pub(super) type Alike = fn(InstrumentId, InstrumentId) -> bool;

/// The instruments to change to first on a shortest way to `goal` that uses only what is `allowed`.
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

/// Those of `others` that `from` does not lead to, or all if it leads to every one.
pub(super) fn unlike(others: InstrumentSet, from: InstrumentId, alike: Alike) -> InstrumentSet {
    let unlike: InstrumentSet = others.iter().filter(|&id| !alike(id, from)).collect();
    if unlike.is_empty() { others } else { unlike }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        composer::bass,
        element::Element,
        scenes::{BassStyle, Scene},
    };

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

    /// The least share of the pairs of an element between which there is a way: as a mean over the
    /// elements, and for every element that is on in a scene. Most changes that the music makes by
    /// itself are then small ones.
    const MEAN: f64 = 0.8;
    const IN_SCENE: f64 = 0.4;

    /// The share of the pairs of a group of which the first instrument leads to the second within
    /// some steps, and those that no other one reaches.
    fn connected(group: InstrumentSet) -> ([f64; 2], InstrumentSet) {
        let ids: Vec<_> = group.iter().collect();
        let reaches = |from, to| {
            from != to
                && first_steps(group.without(from), from, to, InstrumentId::leads_to).is_some()
        };
        let leads = |from: InstrumentId, to| from != to && from.leads_to(to);
        let share = |connects: &dyn Fn(InstrumentId, InstrumentId) -> bool| {
            let count = |&from: &InstrumentId| ids.iter().filter(|&&to| connects(from, to)).count();
            let connected: usize = ids.iter().map(count).sum();
            connected as f64 / (ids.len() * (ids.len() - 1)) as f64
        };
        let is_outsider = |&to: &InstrumentId| !ids.iter().any(|&from| reaches(from, to));
        let outsiders = group.iter().filter(is_outsider).collect();
        ([share(&leads), share(&reaches)], outsiders)
    }

    /// Run with `--nocapture` to see the figures.
    #[test]
    fn most_instruments_can_turn_into_others_of_their_element() {
        use Element::{Bass, Percussion};
        // Kits never turn into each other, and a bass changes only within its style.
        let every = || Element::ALL.into_iter().filter(|&e| e != Percussion);
        let in_style = |basses: InstrumentSet, style| -> InstrumentSet {
            basses.iter().filter(|&id| bass::suits(id, style)).collect()
        };
        let several = |(_, group): &(Element, InstrumentSet)| group.iter().count() > 1;
        for scene in Scene::ALL {
            let controls = scene.controls();
            let on = every().filter(|&element| controls.levels[element].is_on());
            let groups = on.map(|element| match (element, controls.instruments[element]) {
                (Bass, allowed) => (Bass, in_style(allowed, controls.bass_style)),
                other => other,
            });
            for (element, group) in groups.filter(several) {
                let ([direct, all], _) = connected(group);
                println!("{scene:?}, {element:?}: {direct:.2} in one step, {all:.2} in {STEPS}");
                assert!(all >= IN_SCENE, "{scene:?}, {element:?}: {all}");
            }
        }

        let basses = [BassStyle::Long, BassStyle::Plucked]
            .map(|style| (Bass, in_style(InstrumentSet::all_for(Bass), style)));
        let others = every().filter(|&element| element != Bass);
        let others = others.map(|element| (element, InstrumentSet::all_for(element)));
        let mut shares = Vec::new();
        for (element, group) in others.chain(basses).filter(several) {
            let ([direct, all], outsiders) = connected(group);
            let [group, outsiders] = [group, outsiders].map(Vec::from);
            println!("{group:?}: {direct:.2} in one step, {all:.2} in {STEPS}, not {outsiders:?}");
            shares.push(all);
            // An average could hide an element that has fallen apart.
            assert!(outsiders.len() < 2, "{element:?}: {outsiders:?}");
        }
        let mean = shares.iter().sum::<f64>() / shares.len() as f64;
        println!("mean: {mean:.2}");
        assert!(mean >= MEAN, "{mean}");
    }
}
