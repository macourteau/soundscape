//! Which chord may follow which: one pad voice moves, and nothing in the chord clashes.

use serde::{Deserialize, Serialize};

use super::held::LOW_RANGE_ENDS;
use crate::{
    harmony::{Chord, Pitch, PitchClass, PitchClassSet},
    scenes::{Moment, Pull},
};

/// Number of notes the pads hold.
pub(super) const VOICES: usize = 4;

/// The range of the pads: D3, 147 Hz, to E5, 659 Hz.
const LOWEST: Pitch = Pitch(50);
const HIGHEST: Pitch = Pitch(76);

/// Below this pitch, close notes sound muddy.
const CLOSE_FROM: Pitch = Pitch(55);

/// The least distance between neighbouring voices in semitones, there and above.
const LOW_DISTANCE: u8 = 5;
const DISTANCE: u8 = 3;

/// The farthest a voice moves, in semitones.
const LEAP: u8 = 5;

/// Chords a root stays for at least.
const ROOT_STAYS: u64 = 3;

/// How far above the last root the next one is, in semitones, after a step of a fifth.
const FIFTH_DOWN: u8 = 5;
const FIFTH_UP: u8 = 7;

/// Whether a chord can stand on this root: its fifth must be in the scale too.
const fn carries(root: PitchClass, scale: PitchClassSet) -> bool {
    scale.contains(root) && scale.contains(root.up(7))
}

/// A chord as the pads and the bass play it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Voicing {
    /// The notes of the pads, from the lowest.
    pub(super) voices: [Pitch; VOICES],
    pub(super) root: PitchClass,
    /// How many chords the root has stayed for.
    root_age: u64,
    /// The voice that moved last, and the note it left.
    moved: Option<(usize, PitchClass)>,
}

/// What the next chord must and should be.
#[derive(Debug, Clone, Copy)]
pub(super) struct Aim {
    /// The key note.
    pub(super) key: PitchClass,
    /// The notes the chord may use.
    pub(super) scale: PitchClassSet,
    /// Notes the chord should give up, because they are about to leave the scale.
    pub(super) leaving: PitchClassSet,
    /// Whether low notes may be closer than usual. Otherwise the lowest one can be shut in between
    /// its neighbour and the end of the range.
    pub(super) close: bool,
    /// The moment whose chord it should come close to or avoid.
    pub(super) pull: Pull,
}

impl Voicing {
    /// The key note's own chord.
    pub(super) fn home(key: PitchClass, scale: PitchClassSet) -> Self {
        let fifth = key.up(7);
        let major = key.up(4);
        let third = if scale.contains(major) {
            major
        } else {
            key.up(3)
        };
        let frame = |floor| {
            let [a, b] = [key, fifth].map(|class| class.at_or_above(floor));
            a.min(b)
        };
        let first = frame(LOWEST);
        let second = frame(first.up(1));
        let middle = third.at_or_above(second);
        Self {
            voices: [first, second, middle, frame(middle)],
            root: key,
            root_age: 0,
            moved: None,
        }
    }

    pub(super) fn chord(&self) -> Chord {
        let voices = self.voices.iter().map(|pitch| pitch.class());
        Chord {
            root: self.root,
            tones: voices.chain([self.root]).collect(),
        }
    }

    /// The notes of the chord that every element may play in every octave: those without another
    /// note of the chord a semitone away. The root is always safe below the pads as well.
    pub(super) fn open_tones(&self) -> PitchClassSet {
        let tones = self.chord().tones;
        let neighbours = |class: PitchClass| [class.up(1), class.up(11)];
        let alone = |&class: &PitchClass| neighbours(class).iter().all(|&n| !tones.contains(n));
        tones.iter().filter(alone).collect()
    }

    /// A chord that differs by one pad voice, and sometimes also by its root. `draw` picks one of
    /// the possible chords, where smoother ones are likelier. None when there is no such chord.
    pub(super) fn next(&self, aim: Aim, draw: u64) -> Option<Self> {
        self.next_towards(aim, &[], draw)
    }

    /// Like [`Self::next`], but only a chord from which the harmony can go on with each of the
    /// aims in `onward` in turn.
    pub(super) fn next_towards(&self, aim: Aim, onward: &[Aim], draw: u64) -> Option<Self> {
        let chords = || {
            let chords = self.successors(aim);
            chords.filter(|(next, _)| next.can_follow(onward))
        };
        let total: u64 = chords().map(|(_, weight)| weight).sum();
        let mut target = ((u128::from(draw) * u128::from(total)) >> 64) as u64;
        chords().find_map(|(next, weight)| {
            if target < weight {
                return Some(next);
            }
            target -= weight;
            None
        })
    }

    /// Whether there are chords after this one that meet these aims in turn.
    fn can_follow(&self, aims: &[Aim]) -> bool {
        aims.split_first().is_none_or(|(&aim, later)| {
            let mut chords = self.successors(aim);
            chords.any(|(next, _)| next.can_follow(later))
        })
    }

    /// Every possible next chord with its weight.
    fn successors(&self, aim: Aim) -> impl Iterator<Item = (Self, u64)> {
        // A chord that is too close already may take more than one step to open.
        let closest = if aim.close || !self.is_open(LOW_DISTANCE) {
            DISTANCE
        } else {
            LOW_DISTANCE
        };
        let roots = aim.scale.iter().filter(move |&root| {
            let may_change = self.root_age >= ROOT_STAYS
                || !carries(self.root, aim.scale)
                || matches!(aim.pull, Pull::Away(moment) if moment.chord.root == self.root);
            carries(root, aim.scale) && (root == self.root || may_change)
        });
        roots
            .flat_map(move |root| (0..VOICES).map(move |voice| (root, voice)))
            .flat_map(move |(root, voice)| {
                let from = self.voices[voice].0;
                (from - LEAP..=from + LEAP).map(move |to| self.moved(root, voice, Pitch(to)))
            })
            .filter(move |next| {
                next.voices != self.voices && next.is_open(closest) && next.is_clean(aim.scale)
            })
            .map(move |next| {
                let weight = 4096 >> self.cost(&next, aim).min(12);
                (next, (weight << 24) >> next.strain(aim.pull))
            })
    }

    fn moved(&self, root: PitchClass, voice: usize, to: Pitch) -> Self {
        let mut voices = self.voices;
        voices[voice] = to;
        Self {
            voices,
            root,
            root_age: if root == self.root {
                self.root_age + 1
            } else {
                0
            },
            moved: Some((voice, self.voices[voice].class())),
        }
    }

    /// Whether neighbouring voices keep their distance. `low` is that of voices below
    /// [`CLOSE_FROM`].
    fn is_open(&self, low: u8) -> bool {
        self.voices.windows(2).all(|pair| {
            let closest = if pair[0] < CLOSE_FROM { low } else { DISTANCE };
            (pair[0].0 + closest..=pair[0].0 + 12).contains(&pair[1].0)
        })
    }

    /// Whether the chord stays in the scale and the register, without clashes.
    fn is_clean(&self, scale: PitchClassSet) -> bool {
        let [lowest, .., highest] = self.voices;
        if lowest < LOWEST || highest > HIGHEST {
            return false;
        }
        let tones = self.chord().tones;
        let has_third_or_fifth = [3, 4, 7].iter().any(|&up| tones.contains(self.root.up(up)));
        // A semitone against a lower note clashes in any octave, and a tritone between two held
        // notes asks for a resolution that never comes. The bass and the drone hold the root.
        let agreeable = self.voices.iter().enumerate().all(|(index, &upper)| {
            let class = upper.class();
            let voices_agree = self.voices[..index]
                .iter()
                .all(|lower| !matches!(class.above(lower.class()), 1 | 6));
            let agrees_with_root = match class.above(self.root) {
                1 | 6 => false,
                // The root of the drone must stay below, and without a third or a fifth the pads
                // would sound like another chord than the bass.
                11 => has_third_or_fifth && upper > self.root.at_or_above(LOW_RANGE_ENDS),
                _ => true,
            };
            voices_agree && agrees_with_root
        });
        agreeable && tones.len() >= 3 && tones.without(scale).is_empty()
    }

    /// How much a chord resists the pull of a moment. One more makes it half as likely.
    fn strain(&self, pull: Pull) -> u32 {
        let tones = self.chord().tones;
        let same_root = |moment: Moment| u32::from(moment.chord.root == self.root);
        match pull {
            Pull::None => 0,
            Pull::Towards(moment) => {
                let foreign = tones.without(moment.chord.tones).len() as u32;
                3 * foreign + 2 * (1 - same_root(moment))
            }
            Pull::Away(moment) => {
                let familiar = tones.common(moment.chord.tones).len() as u32;
                5 * familiar + 4 * same_root(moment)
            }
        }
    }

    /// How rough the way to `next` is. One more makes it half as likely.
    fn cost(&self, next: &Self, aim: Aim) -> u32 {
        let tones = next.chord().tones;
        let mut cost = 0;
        let mut add = |applies: bool, amount: u32| cost += if applies { amount } else { 0 };

        if let Some((voice, left)) = next.moved {
            let distance = self.voices[voice].0.abs_diff(next.voices[voice].0);
            add(distance > 2, 2);
            add(distance > 4, 2);
            let undone = |(_, previous)| next.voices[voice].class() == previous && previous != left;
            add(self.moved.is_some_and(|(last, _)| last == voice), 4);
            add(self.moved.is_some_and(undone), 4);
        }
        // Keeps the chord in the middle of the register.
        add(next.voices[0] > Pitch(59), 2);
        add(next.voices[VOICES - 1] < Pitch(66), 2);
        add(tones.len() < 4, 1);

        let root = next.root;
        add(!tones.contains(root.up(7)), 2);
        add(!tones.contains(aim.key), 2);
        let third = [root.up(3), root.up(4)];
        add(!third.into_iter().any(|third| tones.contains(third)), 1);
        add(
            root != aim.key,
            match root.above(aim.key) {
                5 | 7 => 2,
                3 | 4 | 8 | 9 => 3,
                _ => 4,
            },
        );
        // A root grows tired, so that harmony never settles for good.
        if root == self.root {
            add(true, (next.root_age / 3).min(4) as u32);
        } else {
            // Falling by a fifth leads somewhere, and rising by one leads back. This is only a
            // preference, because harmony that always goes round the circle becomes predictable.
            add(
                true,
                match root.above(self.root) {
                    FIFTH_DOWN => 0,
                    FIFTH_UP => 2,
                    _ => 1,
                },
            );
        }
        add(!next.is_open(LOW_DISTANCE), 3);
        let leaves = |class: &PitchClass| aim.leaving.contains(*class);
        let voices = next.voices.iter().map(|voice| voice.class());
        let leaving = voices.chain([root]).filter(leaves).count();
        cost + 6 * leaving as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chance::Chance, element::Element, harmony::Mode, instruments::InstrumentSet,
        time::SampleTime,
    };

    fn everywhere() -> impl Iterator<Item = (PitchClass, PitchClassSet)> {
        (0..12).flat_map(|semitones| {
            let key = PitchClass::C.up(semitones);
            Mode::ALL.map(|mode| (key, mode.scale(key)))
        })
    }

    #[test]
    fn every_key_and_mode_starts_on_a_clean_chord() {
        for (key, scale) in everywhere() {
            let voicing = Voicing::home(key, scale);
            assert!(
                voicing.is_open(LOW_DISTANCE) && voicing.is_clean(scale),
                "{voicing:?}"
            );
            assert_eq!(voicing.chord().tones.len(), 3);
        }
    }

    #[test]
    fn chords_go_on_forever_with_one_voice_moving_at_a_time() {
        for (key, scale) in everywhere() {
            let aim = Aim {
                key,
                scale,
                leaving: PitchClassSet::default(),
                pull: Pull::None,
                close: false,
            };
            let mut voicing = Voicing::home(key, scale);
            for step in 0..300 {
                let draw = Chance::new(1).draw(Element::Pads, step, "test");
                let next = voicing.next(aim, draw).expect("there is always a chord");
                let pairs = voicing.voices.iter().zip(&next.voices);
                assert_eq!(pairs.filter(|(a, b)| a != b).count(), 1);
                assert!(
                    next.is_open(LOW_DISTANCE) && next.is_clean(scale),
                    "{next:?}"
                );
                voicing = next;
            }
        }
    }

    #[test]
    fn harmony_prefers_smooth_moves_and_full_chords() {
        let key = PitchClass::D;
        let scale = Mode::Dorian.scale(key);
        let aim = Aim {
            key,
            scale,
            leaving: PitchClassSet::default(),
            pull: Pull::None,
            close: false,
        };
        let mut voicing = Voicing::home(key, scale);
        let chain: Vec<_> = (0..4000)
            .map(|step| {
                let draw = Chance::new(4).draw(Element::Pads, step, "test");
                voicing = voicing.next(aim, draw).expect("there is always a chord");
                voicing
            })
            .collect();
        let share = |holds: &dyn Fn(&Voicing, &Voicing) -> bool| {
            let pairs = chain.windows(2).filter(|pair| holds(&pair[0], &pair[1]));
            pairs.count() as f64 / chain.len() as f64
        };
        let distance = |a: &Voicing, b: &Voicing| -> u8 {
            a.voices
                .iter()
                .zip(&b.voices)
                .map(|(a, b)| a.0.abs_diff(b.0))
                .sum()
        };
        let has = |v: &Voicing, above: &[u8]| {
            let tones = v.chord().tones;
            above.iter().any(|&above| tones.contains(v.root.up(above)))
        };
        let within = |name: &str, share: f64, range: std::ops::Range<f64>| {
            assert!(range.contains(&share), "{name}: {share}");
        };
        within("steps", share(&|a, b| distance(a, b) <= 2), 0.55..0.95);
        within("leaps", share(&|a, b| distance(a, b) > 4), 0.0..0.1);
        within(
            "same voice again",
            share(&|a, b| a.moved.map(|m| m.0) == b.moved.map(|m| m.0)),
            0.0..0.08,
        );
        within(
            "four notes or more",
            share(&|_, v| v.chord().tones.len() >= 4),
            0.7..0.95,
        );
        within("fifth", share(&|_, v| has(v, &[7])), 0.75..1.0);
        within("third", share(&|_, v| has(v, &[3, 4])), 0.4..0.8);
        within(
            "key note",
            share(&|_, v| v.chord().tones.contains(key)),
            0.8..1.0,
        );
        within("key as root", share(&|_, v| v.root == key), 0.35..0.7);
        within(
            "too high",
            share(&|_, v| v.voices[0] > Pitch(59)),
            0.0..0.05,
        );
        within("too low", share(&|_, v| v.voices[3] < Pitch(66)), 0.0..0.05);
        within("root moves", share(&|a, b| a.root != b.root), 0.15..0.3);
    }

    #[test]
    fn roots_fall_by_a_fifth_more_often_than_they_rise_by_one() {
        for mode in Mode::ALL {
            let key = PitchClass::D;
            let scale = mode.scale(key);
            let aim = Aim {
                key,
                scale,
                leaving: PitchClassSet::default(),
                pull: Pull::None,
                close: false,
            };
            let mut voicing = Voicing::home(key, scale);
            let (mut moves, mut falls, mut rises) = (0.0, 0.0, 0.0);
            for step in 0..8000 {
                let draw = Chance::new(5).draw(Element::Pads, step, "test");
                let next = voicing.next(aim, draw).expect("there is always a chord");
                match next.root.above(voicing.root) {
                    0 => {}
                    up => {
                        moves += 1.0;
                        falls += f64::from(u8::from(up == FIFTH_DOWN));
                        rises += f64::from(u8::from(up == FIFTH_UP));
                    }
                }
                voicing = next;
            }
            assert!(falls > 1.3 * rises, "{mode:?}: {falls} {rises}");
            // It stays a preference: most moves are others.
            assert!(falls < 0.5 * moves, "{mode:?}: {falls} of {moves}");
        }
    }

    #[test]
    fn clashing_or_muddy_chords_are_refused() {
        let scale = Mode::Dorian.scale(PitchClass::D);
        let clean = |voices: [u8; VOICES], root| {
            let voicing = Voicing {
                voices: voices.map(Pitch),
                root,
                root_age: 0,
                moved: None,
            };
            voicing.is_open(LOW_DISTANCE) && voicing.is_clean(scale)
        };
        let f = PitchClass::D.up(3);
        assert!(clean([53, 60, 64, 69], f), "a major seventh above the root");
        assert!(
            !clean([52, 57, 60, 69], f),
            "a major seventh below the drone"
        );
        let d = PitchClass::D;
        assert!(clean([50, 57, 60, 65], d));
        assert!(!clean([50, 53, 57, 60], d), "muddy");
        assert!(!clean([48, 57, 60, 65], d), "too low");
        assert!(!clean([57, 62, 69, 77], d), "too high");
        assert!(!clean([52, 57, 62, 65], d), "a minor ninth");
        assert!(!clean([53, 59, 62, 69], d), "a tritone");
        assert!(
            !clean([50, 57, 60, 65], d.up(2)),
            "a minor ninth above the root"
        );
        assert!(!clean([50, 57, 61, 65], d), "a note outside the scale");
        assert!(!clean([50, 57, 62, 69], d), "an empty fifth");
    }

    #[test]
    fn pads_agree_with_the_root_that_the_bass_and_the_drone_hold() {
        let c = PitchClass::C;
        let clean = |voices: [u8; VOICES]| {
            let voicing = Voicing {
                voices: voices.map(Pitch),
                root: c,
                root_age: 0,
                moved: None,
            };
            voicing.is_clean(Mode::Lydian.scale(c))
        };
        assert!(!clean([54, 59, 66, 71]), "B and F sharp over C");
        assert!(!clean([52, 59, 66, 71]), "a tritone, even with the third");
        assert!(!clean([50, 59, 62, 71]), "a major seventh on its own");
        assert!(clean([52, 59, 64, 71]), "a major seventh with the third");
        assert!(clean([55, 59, 62, 67]), "a major seventh with the fifth");
    }

    #[test]
    fn notes_that_leave_the_scale_are_given_up() {
        let key = PitchClass::D;
        let scale = Mode::Dorian.scale(key);
        let third: PitchClassSet = [key.up(3)].into_iter().collect();
        let aim = Aim {
            key,
            scale,
            leaving: third,
            pull: Pull::None,
            close: false,
        };
        let given_up = (0..200).filter(|&slot| {
            let draw = Chance::new(2).draw(Element::Pads, slot, "test");
            let next = Voicing::home(key, scale).next(aim, draw).expect("a chord");
            next.chord().tones.common(third).is_empty()
        });
        assert!(given_up.count() > 180);
    }

    #[test]
    fn lowest_voice_is_not_shut_in_on_the_way_to_another_key() {
        // The D has to go. C is below the range, and the E flat is close to the G.
        let shut_in = Voicing {
            voices: [50, 55, 60, 72].map(Pitch),
            root: PitchClass::D.up(3),
            root_age: 0,
            moved: None,
        };
        let without_d = |close| {
            let c_minor = Mode::Minor.scale(PitchClass::C);
            let aim = Aim {
                key: PitchClass::C,
                scale: c_minor.without([PitchClass::D].into_iter().collect()),
                leaving: PitchClassSet::default(),
                pull: Pull::None,
                close,
            };
            shut_in.next(aim, 0).map(|next| (next, aim))
        };
        assert!(without_d(false).is_none());
        let (chord, aim) = without_d(true).expect("a chord");
        assert!(!chord.is_open(LOW_DISTANCE));
        // From there it goes on, and opens again.
        let mut voicing = chord;
        let relaxed = Aim {
            close: false,
            ..aim
        };
        let opens = (0..20).position(|slot| {
            let draw = Chance::new(3).draw(Element::Pads, slot, "test");
            voicing = voicing.next(relaxed, draw).expect("a chord");
            voicing.is_open(LOW_DISTANCE)
        });
        assert!(opens.is_some());
    }

    #[test]
    fn chord_on_the_root_of_a_moment_resists_moving_on_and_not_staying() {
        let on = |root| Voicing {
            voices: [50, 57, 60, 65].map(Pitch),
            root,
            root_age: 0,
            moved: None,
        };
        let there = on(PitchClass::D);
        let elsewhere = on(PitchClass::D.up(3));
        let moment = Moment {
            time: SampleTime(0),
            key: PitchClass::D,
            mode: Mode::Dorian,
            chord: there.chord(),
            instruments: InstrumentSet::default(),
        };
        assert_eq!(there.strain(Pull::Towards(moment)), 0);
        assert!(elsewhere.strain(Pull::Towards(moment)) > 0);
        let [there, elsewhere] = [there, elsewhere].map(|chord| chord.strain(Pull::Away(moment)));
        assert!(there > elsewhere + 2, "much less likely");
        assert!(elsewhere > 0, "all its notes are familiar");
    }
}
