//! How the key and mode move: always to a scale that differs by at most one note.

use serde::{Deserialize, Serialize};

use super::Wishes;
use crate::{
    harmony::{Mode, PitchClass, PitchClassSet},
    scenes::Moment,
};

/// How far the harmony may wander from the listener's key and mode.
#[derive(Debug, Clone, Copy)]
struct Reach {
    /// Fifths.
    key: i8,
    /// Modes brighter or darker.
    mode: i8,
}

impl Reach {
    const FARTHEST: Self = Self { key: 3, mode: 2 };

    /// How far a temperature takes it.
    const fn at(temperature: u16) -> Self {
        match temperature {
            0..300 => Self { key: 1, mode: 1 },
            300..=700 => Self { key: 2, mode: 1 },
            _ => Self::FARTHEST,
        }
    }

    /// Without what the listener forbids.
    const fn permitted(self, wishes: Wishes) -> Self {
        Self {
            key: if wishes.key_may_change { self.key } else { 0 },
            mode: if wishes.mode_may_change { self.mode } else { 0 },
        }
    }
}

/// A key note and the scale on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Tonality {
    pub(super) key: PitchClass,
    pub(super) mode: Mode,
}

/// The direction of a move: one fifth up or one mode brighter, or the reverse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Up,
    Down,
}

use Direction::{Down, Up};

impl Direction {
    const fn sign(self) -> i8 {
        match self {
            Up => 1,
            Down => -1,
        }
    }

    const fn reverse(self) -> Self {
        match self {
            Up => Down,
            Down => Up,
        }
    }
}

/// What a wandering move changes, as drawn by chance.
#[derive(Debug, Clone, Copy)]
pub(super) struct Whim {
    /// Whether the key moves rather than the mode.
    pub(super) key: bool,
    /// Whether it heads a fifth up, or for a brighter mode.
    pub(super) up: bool,
    /// Whether a moving key takes the mode along where that leaves every note of the scale as it
    /// is.
    pub(super) keep_notes: bool,
}

impl Tonality {
    pub(super) fn scale(self) -> PitchClassSet {
        self.mode.scale(self.key)
    }

    /// The next tonality on the way to `home`. It gets there in at most six moves.
    pub(super) fn towards(self, home: Self) -> Self {
        let sharps = circle(home.sharps() - self.sharps());
        if sharps.abs() <= 1 {
            return home;
        }
        let direction = if sharps > 0 { Up } else { Down };
        let mode_helps = (home.mode_height() - self.mode_height()) * direction.sign() > 0;
        if mode_helps && let Some(mode) = self.mode_moved(direction) {
            return Self { mode, ..self };
        }
        self.key_moved(direction)
    }

    pub(super) const fn of(moment: Moment) -> Self {
        Self {
            key: moment.key,
            mode: moment.mode,
        }
    }

    /// Whether this tonality is where the listener lets the music be. A lower temperature does not
    /// call back a harmony that went far while it was higher.
    pub(super) fn is_allowed(self, wishes: Wishes) -> bool {
        self.is_within(Reach::FARTHEST.permitted(wishes), wishes.home)
    }

    fn is_within(self, reach: Reach, home: Self) -> bool {
        let [key, mode] = self.distance(home);
        key <= reach.key && mode <= reach.mode
    }

    /// Fifths and modes between two tonalities.
    const fn distance(self, other: Self) -> [i8; 2] {
        [
            circle(self.fifths() - other.fifths()).abs(),
            (self.mode_height() - other.mode_height()).abs(),
        ]
    }

    /// Where a whim leads. None when the listener does not allow such a move.
    pub(super) fn wander(self, whim: Whim, wishes: Wishes) -> Option<Self> {
        let home = wishes.home;
        let reach = Reach::at(wishes.temperature).permitted(wishes);
        let distance = |from: Self| from.distance(home).into_iter().sum::<i8>();
        let may_go = |to: &Self| {
            // From too far away, any step that comes nearer is welcome.
            to.is_within(reach, home) || to.is_allowed(wishes) && distance(*to) < distance(self)
        };
        let first = if whim.up { Up } else { Down };
        let both_ways = [first, first.reverse()];
        let moves = both_ways.map(|direction| {
            if !whim.key {
                let mode = self.mode_moved(direction)?;
                return Some(Self { mode, ..self });
            }
            let moved = self.key_moved(direction);
            let same_notes = self
                .mode_moved(direction.reverse())
                .map(|mode| Self { mode, ..moved })
                .filter(|to| whim.keep_notes && may_go(to));
            Some(same_notes.unwrap_or(moved))
        });
        moves.into_iter().flatten().find(may_go)
    }

    fn key_moved(self, direction: Direction) -> Self {
        let fifth = match direction {
            Up => 7,
            Down => 5,
        };
        Self {
            key: self.key.up(fifth),
            ..self
        }
    }

    fn mode_moved(self, direction: Direction) -> Option<Mode> {
        let index = match direction {
            Up => (self.mode as usize).checked_sub(1)?,
            Down => self.mode as usize + 1,
        };
        Mode::ALL.get(index).copied()
    }

    /// Position of the key note in the circle of fifths.
    const fn fifths(self) -> i8 {
        (self.key.above(PitchClass::C) * 7 % 12).cast_signed()
    }

    /// Higher for brighter modes.
    const fn mode_height(self) -> i8 {
        -(self.mode as i8)
    }

    /// Position of the scale in the circle of fifths. Neighbours differ by one note.
    fn sharps(self) -> i8 {
        self.fifths() + self.mode_height()
    }
}

/// The shortest way around the circle of fifths for a distance, from -6 to 5.
const fn circle(distance: i8) -> i8 {
    (distance + 6).rem_euclid(12) - 6
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{scenes::Pull, time::Tempo};

    fn all() -> impl Iterator<Item = Tonality> {
        (0..12).flat_map(|semitones| {
            let key = PitchClass::C.up(semitones);
            Mode::ALL.map(|mode| Tonality { key, mode })
        })
    }

    fn notes_changed(from: Tonality, to: Tonality) -> usize {
        from.scale().without(to.scale()).len()
    }

    #[test]
    fn every_way_home_changes_one_note_at_a_time() {
        for (from, home) in all().flat_map(|from| all().map(move |home| (from, home))) {
            let mut at = from;
            let mut moves = 0;
            while at != home {
                let next = at.towards(home);
                assert!(notes_changed(at, next) <= 1, "{at:?} to {next:?}");
                if from.key == home.key {
                    assert_eq!(next.key, home.key, "a foreign key on the way");
                }
                at = next;
                moves += 1;
            }
            assert!(moves <= 6, "{moves} moves from {from:?} to {home:?}");
        }
    }

    #[test]
    fn relative_keys_are_one_move_apart() {
        let [major, minor] = [
            (PitchClass::D.up(10), Mode::Major),
            (PitchClass::D.up(7), Mode::Minor),
        ]
        .map(|(key, mode)| Tonality { key, mode });
        assert_eq!(notes_changed(major, minor), 0);
        assert_eq!(major.towards(minor), minor);
    }

    #[test]
    fn key_can_move_without_changing_a_note() {
        let home = Tonality {
            key: PitchClass::D,
            mode: Mode::Dorian,
        };
        let mut wishes = Wishes {
            home,
            key_may_change: true,
            mode_may_change: true,
            tempo: Tempo::MIN,
            temperature: 420,
            pull: Pull::None,
        };
        let whim = Whim {
            key: true,
            up: true,
            keep_notes: true,
        };
        let minor = Tonality {
            key: PitchClass::D.up(7),
            mode: Mode::Minor,
        };
        assert_eq!(home.wander(whim, wishes), Some(minor));
        assert_eq!(notes_changed(home, minor), 0);
        wishes.mode_may_change = false;
        let dorian = Tonality {
            mode: Mode::Dorian,
            ..minor
        };
        assert_eq!(home.wander(whim, wishes), Some(dorian));
    }

    #[test]
    fn wandering_respects_both_permissions_and_stays_near_home() {
        let whims = (0..8).map(|bits| Whim {
            key: bits & 1 != 0,
            up: bits & 2 != 0,
            keep_notes: bits & 4 != 0,
        });
        let whims: Vec<_> = whims.collect();
        let settings = all().flat_map(|home| (0..4).map(move |bits| (home, bits)));
        let temperatures = [(100, 1, 1), (420, 2, 1), (1000, 3, 2)];
        let settings =
            settings.flat_map(|(home, bits)| temperatures.map(|reach| (home, bits, reach)));
        for (home, permissions, (temperature, keys, modes)) in settings {
            let wishes = Wishes {
                home,
                key_may_change: permissions & 1 != 0,
                mode_may_change: permissions & 2 != 0,
                tempo: Tempo::MIN,
                temperature,
                pull: Pull::None,
            };
            let mut reached = vec![home];
            let mut next = 0;
            while let Some(&from) = reached.get(next) {
                next += 1;
                for whim in &whims {
                    let Some(to) = from.wander(*whim, wishes) else {
                        continue;
                    };
                    assert_eq!(from.key != to.key, whim.key);
                    if whim.key && !whim.keep_notes {
                        assert_eq!(from.mode, to.mode);
                    }
                    assert!(notes_changed(from, to) <= 1);
                    assert_ne!(from, to);
                    assert!(wishes.key_may_change || to.key == home.key);
                    assert!(wishes.mode_may_change || to.mode == home.mode);
                    if !reached.contains(&to) {
                        reached.push(to);
                    }
                }
            }
            let mode = home.mode as usize;
            let modes = (mode + modes).min(Mode::ALL.len() - 1) - mode.saturating_sub(modes) + 1;
            let keys = 2 * keys + 1;
            let expected = match permissions {
                0 => 1,
                1 => keys,
                2 => modes,
                _ => keys * modes,
            };
            assert_eq!(reached.len(), expected, "{wishes:?}");
        }
    }

    #[test]
    fn harmony_that_went_far_may_only_come_nearer_when_it_cools() {
        let home = Tonality {
            key: PitchClass::D,
            mode: Mode::Dorian,
        };
        let wishes = Wishes {
            home,
            key_may_change: true,
            mode_may_change: true,
            tempo: Tempo::MIN,
            temperature: 100,
            pull: Pull::None,
        };
        let far = Tonality {
            key: PitchClass::D.up(9),
            ..home
        };
        assert!(far.is_allowed(wishes));
        for up in [false, true] {
            let whim = Whim {
                key: true,
                up,
                keep_notes: false,
            };
            let nearer = Tonality {
                key: PitchClass::D.up(2),
                ..home
            };
            assert_eq!(far.wander(whim, wishes), Some(nearer));
        }
    }
}
