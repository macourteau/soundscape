//! Unison: a note that is played by three voices, slightly out of tune with each other.
//!
//! The main voice is in the centre. Its two companions lean to one side each, one a little sharp and
//! one a little flat, and start anywhere in their cycle. All three are heard on a single speaker, so
//! the sound keeps its body there and still moves as unison does. Two equal voices, one on each
//! side, would cancel there every few seconds, and companions that are only opposite on the two
//! sides would be gone.

use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

/// What a companion adds to both sides alike and what it adds to one and takes from the other, next
/// to the main voice, high up and fully out.
///
/// If the companions of a partial stay within this limit, its two sides are never more than a
/// quarter of a cycle apart: the square of what both add to the two sides alike and the square of
/// what both add in opposition must not be more than 1 together. One speaker then plays at most 3 dB
/// less than two at any moment, whatever the detune and the phases. More voices would have to share
/// the same room and be narrower.
const ALIKE: f32 = 0.25;
const OPPOSITE: f32 = 0.43;

/// The strength of companions at a frequency, from 0 to 1.
///
/// Below about 150 Hz they fade, because a body that comes and goes is not calm. That is a little
/// lower than where other sounds get narrow, which makes up for companions being less wide.
pub(super) fn strength_at(hertz: f32) -> f32 {
    hertz / (hertz + 150.0)
}

/// How far the companions are out at the start of each note.
const AT_FIRST: f32 = 0.15;

/// How a note is doubled.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Unison {
    /// From 0, where a sound has what else its method does for its width, to 1, where it has the
    /// two companions of unison.
    pub amount: f32,
    /// Seconds that the companions need to come out, and to go back again.
    pub opening: f32,
}

impl Unison {
    /// A single voice.
    pub const NONE: Self = Self {
        amount: 0.0,
        opening: 10.0,
    };

    /// Companions that need some seconds to come out, and as long to go back.
    #[must_use]
    pub const fn opening_in(seconds: f32) -> Self {
        Self {
            amount: 1.0,
            opening: seconds,
        }
    }

    /// On the way from this one, at 0, to another one, at 1.
    pub(super) fn blend(self, to: Self, progress: f32) -> Self {
        Self {
            amount: self.amount + (to.amount - self.amount) * progress,
            opening: self.opening * (to.opening / self.opening).powf(progress),
        }
    }

    /// The place in the coming and going of the companions, from 0 to 1, after some more seconds.
    pub(super) fn later(self, place: f32, seconds: f32) -> f32 {
        (place + seconds / (2.0 * self.opening)).fract()
    }

    /// What the two companions add to both sides alike and in opposition, next to the main voice.
    ///
    /// Without unison, there is only the first one, in opposition, as strong as `alone` says.
    /// `strength` is that of the companions of unison, and `width` how far they lean, from 0 to 1.
    pub(super) fn companions(self, alone: f32, strength: f32, width: f32) -> [[f32; 2]; 2] {
        let alike = self.amount * strength * ALIKE;
        let opposite = self.amount * strength * width * OPPOSITE;
        [
            [alike, opposite + (1.0 - self.amount) * alone],
            [alike, -opposite],
        ]
    }
}

/// How far the companions are out at a place in their coming and going, up to 1.
pub(super) fn openness(place: f32) -> f32 {
    1.0 - (1.0 - AT_FIRST) * 0.5 * (1.0 + (TAU * place).cos())
}

/// The gain that keeps a voice as loud as it is alone, however strong its companions are.
pub(super) fn as_loud(companions: &[[f32; 2]; 2]) -> f32 {
    let power: f32 = companions.iter().flatten().map(|gain| gain * gain).sum();
    (1.0 + power).sqrt().recip()
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::{
        audio::SAMPLE_RATE,
        chance::Chance,
        element::Element,
        harmony::Pitch,
        instruments::{AnyInstrument, InstrumentId, Profile, testing::Player},
        music::Music,
        test_sound::{Bands, Recording, each},
    };

    /// The instruments in unison.
    fn all() -> impl Iterator<Item = InstrumentId> {
        let every = InstrumentId::ALL.into_iter();
        every.filter(|id| id.definition().profile.unison != Unison::NONE)
    }

    /// The same instrument without its unison.
    fn plain(id: InstrumentId) -> Profile {
        Profile {
            unison: Unison::NONE,
            ..id.definition().profile
        }
    }

    /// The most that a partial may lose on one speaker at any moment, against what two play then.
    const LOSS: f64 = 3.1;
    /// How far a partial may sink on one speaker below its own usual level on two.
    const DIP: f64 = 8.0;
    /// How far some partial has to move on one speaker, or it is no unison there.
    const MOVES: f64 = 2.0;
    /// Depth of what is faster than 2 Hz.
    const WAVER: f64 = 0.03;

    fn hertz(pitch: u8) -> f64 {
        Music::default().frequency(Pitch(pitch))
    }

    /// Notes from the bottom to the top of where the composer puts an element.
    fn notes(id: InstrumentId) -> &'static [u8] {
        match id.definition().element {
            Element::Pads => &[48, 55, 62, 69, 76],
            _ => &[62, 69, 76, 84],
        }
    }

    fn chords(id: InstrumentId) -> &'static [&'static [u8]] {
        match id.definition().element {
            Element::Pads => &[
                &[53, 57, 60, 64],
                &[50, 55, 64, 69],
                &[50, 59, 64, 69],
                &[48, 55, 60, 67],
            ],
            _ => &[&[69, 74], &[67, 74, 79], &[64, 67, 71]],
        }
    }

    /// Plays some notes for as long as they stay heard. Nothing else than the unison moves them.
    fn play(id: InstrumentId, profile: &Profile, take: u32, pitches: &[u8]) -> Recording {
        let mut player = Player::new(id);
        player.profile = Profile {
            motion: 0.0,
            ..*profile
        };
        player.take = take;
        for &pitch in pitches {
            player.press(pitch);
        }
        if matches!(id.build(), AnyInstrument::Struck(_)) {
            player.play(profile.attack);
            player.play(8.0)
        } else {
            player.play(profile.attack * 2.5 + profile.decay);
            player.play(40.0)
        }
    }

    /// What one partial does over time.
    #[derive(Debug, Clone, Copy)]
    struct Course {
        /// Its usual level on two speakers in decibels.
        level: f64,
        /// The most that one speaker plays less than two at the same moment, and on average.
        loss: f64,
        mean_loss: f64,
        /// How far one speaker sinks below the usual level of two.
        dip: f64,
        /// Between the 5% of the time where it is quietest on one speaker and the 5% where it is
        /// loudest.
        moves: f64,
        /// Depth of the strongest regular change of level at 2.2 to 14 times per second, on the
        /// left or on one speaker.
        waver: f64,
        /// Power of the difference of the sides against that of their sum, in decibels.
        width: f64,
    }

    /// Follows one partial, after the even fading of a struck note is taken out.
    fn follow(heard: &Recording, hertz: f64) -> Course {
        /// Moments per second.
        const RATE: usize = 40;
        let courses = [
            heard.course(hertz, RATE),
            heard.swapped().course(hertz, RATE),
        ];
        let size = |[x, y]: [f64; 2]| x * x + y * y;
        let count = courses[0].len();
        let sides = |at: usize| [courses[0][at], courses[1][at]];
        let both: Vec<_> = (0..count)
            .map(|at| sides(at).map(size).iter().sum::<f64>() / 2.0 + 1e-30)
            .collect();
        let [one, apart]: [Vec<_>; 2] = [1.0, -1.0].map(|sign| {
            let part = |at: usize| {
                let [left, right] = sides(at);
                let part: [_; 2] = std::array::from_fn(|i| f64::midpoint(left[i], sign * right[i]));
                size(part) + 1e-30
            };
            (0..count).map(part).collect()
        });
        let decibels = |power: f64| 10.0 * power.log10();
        let mean = |values: &mut dyn Iterator<Item = f64>| values.sum::<f64>() / count as f64;
        // The line through the levels: where it is in the middle, and how fast it falls.
        let middle = (count as f64 - 1.0) / 2.0;
        let height = mean(&mut both.iter().map(|&power| decibels(power)));
        let offset = |at: usize| at as f64 - middle;
        let slope = mean(&mut (0..count).map(|at| decibels(both[at]) * offset(at)))
            / mean(&mut (0..count).map(|at| offset(at).powi(2)));
        let evenly = |at: usize| 10_f64.powf(-slope * offset(at) / 10.0);
        let usual = mean(&mut (0..count).map(|at| both[at] * evenly(at)));

        let mut levels: Vec<_> = (0..count)
            .map(|at| decibels(one[at] * evenly(at) / usual))
            .collect();
        let waver = |power: &dyn Fn(usize) -> f64| {
            let mean = mean(&mut (0..count).map(|at| power(at) * evenly(at)));
            let depth = |hertz: f64| {
                let (mut cos, mut sin) = (0.0, 0.0);
                for at in 0..count {
                    let hann = 1.0 - (TAU * at as f64 / count as f64).cos();
                    let (s, c) = (TAU * hertz * at as f64 / RATE as f64).sin_cos();
                    let level = (power(at) * evenly(at) / mean - 1.0) * hann;
                    cos += level * c;
                    sin += level * s;
                }
                cos.hypot(sin) / count as f64
            };
            (22..=140)
                .map(|tenths| depth(f64::from(tenths) / 10.0))
                .fold(0.0, f64::max)
        };
        let waver = waver(&|at| size(courses[0][at])).max(waver(&|at| one[at]));
        let losses = (0..count).map(|at| decibels(both[at] / one[at]));
        let power = |powers: &[f64]| mean(&mut (0..count).map(|at| powers[at] * evenly(at)));
        levels.sort_by(f64::total_cmp);
        Course {
            level: height,
            loss: losses.fold(0.0, f64::max),
            mean_loss: decibels(power(&both) / power(&one)),
            dip: -levels[0],
            moves: levels[count * 19 / 20] - levels[count / 20],
            waver,
            width: decibels(power(&apart) / power(&one)),
        }
    }

    /// Follows the partials of a note that are at most 40 dB weaker than the strongest one.
    fn partials(heard: &Recording, id: InstrumentId, pitch: u8) -> Vec<(f64, Course)> {
        let profile = id.definition().profile;
        // The others of a bell move to notes of the harmony.
        let own = profile.partials.iter().filter(|partial| {
            partial.is_heard()
                && (partial.ratio.fract() == 0.0 || partial.ratio > 5.0)
                && partial.damping < 1.2
        });
        let courses = own
            .map(|partial| f64::from(partial.ratio) * hertz(pitch))
            .filter(|&hertz| hertz < 10_000.0)
            .map(|hertz| (hertz, follow(heard, hertz)));
        let courses: Vec<_> = courses.collect();
        let strongest = courses.iter().map(|(_, course)| course.level);
        let strongest = strongest.fold(f64::MIN, f64::max);
        let is_heard = |(_, course): &(f64, Course)| course.level > strongest - 40.0;
        courses.into_iter().filter(is_heard).collect()
    }

    /// What is wrong with unison on one speaker, if anything.
    fn fault_on_one_speaker(courses: &[(f64, Course)]) -> Option<String> {
        for (hertz, course) in courses {
            if course.loss > LOSS || course.dip > DIP {
                return Some(format!("{hertz:.0} Hz cancels: {course:?}"));
            }
        }
        // The lows stay calm.
        let most = courses.iter().map(|(_, course)| course.moves);
        let most = most.fold(0.0, f64::max);
        (most < MOVES).then(|| format!("nothing moves by more than {most:.1} dB"))
    }

    #[test]
    fn single_notes_keep_their_body_and_stay_unison_on_one_speaker() {
        let cases = all().flat_map(|id| notes(id).iter().map(move |&pitch| (id, pitch)));
        each(cases, |(id, pitch)| {
            let mut calm = 0;
            for take in 0..6 {
                let heard = play(id, &id.definition().profile, take, &[pitch]);
                let courses = partials(&heard, id, pitch);
                for (hertz, c) in &courses {
                    println!(
                        "{id:?} {pitch} take {take}, {hertz:.0} Hz: at worst {:.1} dB less, on \
                         average {:.1}, dips by {:.1}, moves by {:.1}, waver {:.3}, sides {:.1} dB",
                        c.loss, c.mean_loss, c.dip, c.moves, c.waver, c.width
                    );
                    assert!(c.waver < WAVER, "{id:?} {pitch} {take} {hertz}: {c:?}");
                }
                let fault = fault_on_one_speaker(&courses);
                // A struck note may fade before slow companions have gone through a whole beat.
                let is_struck = matches!(id.build(), AnyInstrument::Struck(_));
                let is_calm = fault
                    .as_ref()
                    .is_some_and(|fault| fault.starts_with("nothing"));
                calm += u32::from(is_calm);
                assert!(
                    fault.is_none() || is_struck && is_calm,
                    "{id:?} {pitch} {take}: {fault:?}"
                );
            }
            assert!(calm <= 2, "{id:?} {pitch}: {calm} of 6 notes hardly move");
        });
    }

    /// Some seconds of voices given by their levels on the left and on the right and their
    /// distance from 440 Hz. They start at random phases.
    fn voices(take: u64, voices: &[([f64; 2], f64)]) -> Recording {
        let mut heard = Recording::default();
        let phase = |voice: usize| {
            let draw = Chance::new(voice as u32).draw(Element::Pads, take, "phase");
            draw as f64 / u64::MAX as f64
        };
        for at in 0..40 * SAMPLE_RATE {
            let mut sides = [0.0; 2];
            for (index, (levels, detune)) in voices.iter().enumerate() {
                let cycles = (440.0 + detune) * f64::from(at) / f64::from(SAMPLE_RATE);
                let sine = (TAU * (cycles + phase(index)).fract()).sin();
                for (side, level) in sides.iter_mut().zip(levels) {
                    *side += level * sine;
                }
            }
            heard.left.push(sides[0] as f32);
            heard.right.push(sides[1] as f32);
        }
        heard
    }

    #[test]
    fn rejected_kinds_of_unison_fail_on_one_speaker() {
        let fault = |take, list: &[([f64; 2], f64)]| {
            fault_on_one_speaker(&[(440.0, follow(&voices(take, list), 440.0))])
        };
        for take in 0..4 {
            // Two equal voices, one on each side.
            let apart = fault(take, &[([1.0, 0.0], -0.15), ([0.0, 1.0], 0.15)]);
            println!("one voice on each side: {apart:?}");
            assert!(apart.is_some_and(|fault| fault.contains("cancels")));
            // Companions that are opposite on the two sides.
            let opposite = fault(
                take,
                &[([1.0, 1.0], 0.0), ([0.4, -0.4], 0.2), ([-0.4, 0.4], -0.25)],
            );
            println!("companions in opposition: {opposite:?}");
            assert!(opposite.is_some_and(|fault| fault.contains("nothing moves")));
            // Those of this module, between the two.
            let [right, left] = [ALIKE - OPPOSITE, ALIKE + OPPOSITE].map(f64::from);
            let ours = fault(
                take,
                &[
                    ([1.0, 1.0], 0.0),
                    ([left, right], 0.2),
                    ([right, left], -0.25),
                ],
            );
            assert!(ours.is_none(), "{ours:?}");
        }
    }

    #[test]
    fn sides_are_never_more_than_a_quarter_of_a_cycle_apart() {
        for step in 0..=10 {
            let unison = Unison {
                amount: step as f32 / 10.0,
                ..Unison::NONE
            };
            // What a pad, the widest of all, has without unison.
            let [first, second] = unison.companions(0.78, 1.0, 1.0);
            let alike = first[0] + second[0];
            let opposite = first[1].abs() + second[1].abs();
            assert!(alike.powi(2) + opposite.powi(2) <= 1.0, "{unison:?}");
        }
    }

    #[test]
    fn chords_lose_no_more_on_one_speaker_and_waver_no_more_than_without_unison() {
        let cases = all().flat_map(|id| chords(id).iter().map(move |&chord| (id, chord)));
        each(cases, |(id, chord)| {
            let measure = |mut profile: Profile| {
                // An open filter brings out the upper partials.
                profile.brightness = 0.8;
                let (mut mean_loss, mut loss, mut waver) = (0.0_f32, 0.0_f64, 0.0_f64);
                for take in 0..3 {
                    let heard = play(id, &profile, take, chord);
                    let [right, mono] = [heard.swapped(), heard.mono()];
                    mean_loss = mean_loss.max(heard.loudness() - mono.loudness());
                    let bands = [&heard, &right, &mono].map(Recording::levels_in_bands);
                    waver = bands
                        .iter()
                        .map(|b| b.waver(2.2, 14.0))
                        .fold(waver, f64::max);
                    loss = loss.max(usual_loss(&bands));
                }
                (mean_loss, loss, waver)
            };
            let [ours, usual] = [id.definition().profile, plain(id)].map(measure);
            println!(
                "{id:?} {chord:?}: {:.2} dB less on one speaker, usually {:.2}; up to {:.1} \
                 in one band, usually {:.1}; waver {:.3}, usually {:.3}",
                ours.0, usual.0, ours.1, usual.1, ours.2, usual.2
            );
            assert!(ours.0 < 1.5, "{id:?} {chord:?}");
            assert!(ours.1 < usual.1.max(7.0), "{id:?} {chord:?}");
            assert!(ours.2 < usual.2 + 0.02, "{id:?} {chord:?}");
        });
    }

    /// The most that one speaker plays less than two in any band, in decibels, but for 5% of the
    /// moments in which the band is not far below its usual level.
    ///
    /// Two notes that share a partial, such as the third one of a note and the second one of its
    /// fifth, cancel it from time to time with or without unison, so there is no limit that always
    /// holds as there is for a single note.
    fn usual_loss([left, right, mono]: &[Bands; 3]) -> f64 {
        let loudest = left.means().fold(0.0, f64::max);
        let bands = left.means().enumerate();
        let bands = bands.filter(|(_, mean)| *mean > loudest / 1000.0);
        let losses = bands.map(|(band, mean)| {
            let both = |at: usize| f64::midpoint(left.0[band][at], right.0[band][at]);
            let heard = (0..left.0[band].len()).filter(|&at| both(at) > mean / 4.0);
            let losses = heard.map(|at| 10.0 * (both(at) / mono.0[band][at]).log10());
            let mut losses: Vec<_> = losses.collect();
            losses.sort_by(f64::total_cmp);
            losses[(losses.len() - 1) * 19 / 20]
        });
        losses.fold(0.0, f64::max)
    }

    #[test]
    fn unison_is_as_loud_as_a_single_voice() {
        each(all(), |id| {
            let loudness = |profile: Profile| {
                let powers = notes(id).iter().flat_map(|&pitch| {
                    (0..12).map(move |take| {
                        let heard = play(id, &profile, take, &[pitch]);
                        10_f32.powf(heard.loudness() / 10.0)
                    })
                });
                10.0 * powers.sum::<f32>().log10()
            };
            let louder = loudness(id.definition().profile) - loudness(plain(id));
            println!("{id:?}: {louder:+.2} dB");
            assert!(louder.abs() < 0.3, "{id:?}: {louder}");
        });
    }

    #[test]
    fn companions_come_out_and_go_back() {
        each(all(), |id| {
            let unison = id.definition().profile.unison;
            let out = |seconds| openness(unison.later(0.0, seconds));
            let time = unison.opening;
            assert!(out(0.0) < 0.2 && out(2.0 * time) < 0.2, "{id:?}");
            assert!(out(time) > 0.99, "{id:?}");
        });
    }
}
