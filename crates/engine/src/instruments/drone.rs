//! Instruments that hold the ground note.

use super::{Definition, Drift, Profile, harmonics};
use crate::element::Element;

/// How the drones drift that do not come and go.
const STEADY: Drift = Drift {
    attack: 0.3,
    release: 0.3,
    motion: 0.15,
    motion_time: 0.6,
    tide: 0.3,
    ..Drift::NONE
};

/// Few harmonics, like the stops of a small organ, swelling one after the other.
pub(super) const SLOW_ORGAN: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0714,
        attack: 3.0,
        release: 5.0,
        partials: harmonics(&[
            1.0, 0.6, 0.42, 0.34, 0.08, 0.16, 0.04, 0.12, 0.0, 0.04, 0.0, 0.03,
        ]),
        detune: 0.12,
        cutoff: 700.0,
        motion: 0.55,
        motion_time: 40.0,
        tide: 0.4,
        width: 0.6,
        reverb_send: 0.3,
        ..Profile::PLAIN
    },
    drift: STEADY,
    effects: &[],
};

/// Many harmonics that move more, like a harmonium with the lid closed.
pub(super) const SOFT_REED: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0755,
        attack: 4.0,
        release: 5.0,
        partials: harmonics(&[
            0.8, 0.7, 0.75, 0.55, 0.6, 0.42, 0.45, 0.32, 0.34, 0.25, 0.26, 0.2, 0.2, 0.16, 0.15,
            0.12,
        ]),
        detune: 0.18,
        cutoff: 480.0,
        motion: 0.55,
        motion_time: 28.0,
        tide: 0.4,
        width: 0.7,
        reverb_send: 0.3,
        ..Profile::PLAIN
    },
    drift: STEADY,
    effects: &[],
};

/// The slow organ with a wind that comes and goes: its stops swell nearly from silence, and its
/// filter opens much wider.
pub(super) const BREATHING_ORGAN: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.097,
        motion: 0.85,
        motion_time: 34.0,
        tide: 0.9,
        ..SLOW_ORGAN.profile
    },
    drift: Drift {
        // More would make it louder and quieter as a whole.
        motion: 0.06,
        tide: 0.6,
        ..STEADY
    },
    effects: &[],
};

/// The soft reed, moving in the same way.
pub(super) const BREATHING_REED: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0924,
        motion: 0.85,
        motion_time: 30.0,
        tide: 0.9,
        ..SOFT_REED.profile
    },
    drift: Drift {
        motion: 0.06,
        tide: 0.6,
        ..STEADY
    },
    effects: &[],
};

/// A stopped organ pipe, which has only the odd harmonics.
pub(super) const HOLLOW_PIPE: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0889,
        attack: 3.0,
        release: 5.0,
        partials: harmonics(&[1.0, 0.0, 0.36, 0.0, 0.14, 0.0, 0.06]),
        detune: 0.12,
        cutoff: 650.0,
        motion: 0.5,
        motion_time: 36.0,
        tide: 0.4,
        width: 0.6,
        reverb_send: 0.35,
        ..Profile::PLAIN
    },
    drift: STEADY,
    effects: &[],
};

/// A bowl rubbed along its rim: almost a sine, which sways slowly from side to side.
pub(super) const RUBBED_BOWL: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0821,
        attack: 5.0,
        release: 7.0,
        partials: harmonics(&[1.0, 0.45, 0.15, 0.05]),
        detune: 0.4,
        // High notes are nearly pure, and the lowest keep enough harmonics for small speakers.
        cutoff: 300.0,
        motion: 0.35,
        motion_time: 30.0,
        tide: 0.3,
        width: 0.8,
        reverb_send: 0.45,
        ..Profile::PLAIN
    },
    drift: STEADY,
    effects: &[],
};

/// Someone blowing softly across a bottle, in long breaths that open and close the sound.
///
/// Its breath stays far below the tone, because noise next to a tone makes it quiver. The lowest
/// notes have none around their fundamental, where it would rumble. Theirs is heard around the third
/// and fourth harmonic.
pub(super) const BLOWN_BOTTLE: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0966,
        attack: 4.0,
        release: 5.0,
        partials: harmonics(&[1.0, 0.06, 0.3, 0.2]),
        detune: 0.1,
        air: 0.2,
        cutoff: 450.0,
        motion: 0.7,
        motion_time: 18.0,
        tide: 0.7,
        width: 0.7,
        reverb_send: 0.35,
        ..Profile::PLAIN
    },
    drift: STEADY,
    effects: &[],
};

/// A long string that hums while its overtones come forward one after the other.
///
/// The first few are stronger than the fundamental, as where the body of an instrument is small for
/// its string. Many high ones would buzz. The fifth harmonic is left out, because it would sound as
/// a major third over a minor chord whenever it comes forward. In a fifth, a ninth one would flutter
/// against the sixth one of the upper note, and so would the sixth one against the fourth if the
/// pairs swayed faster.
pub(super) const HUMMING_STRING: Definition = Definition {
    element: Element::Drone,
    profile: Profile {
        level: 0.0672,
        attack: 4.0,
        release: 6.0,
        partials: harmonics(&[0.6, 0.7, 0.8, 0.7, 0.0, 0.55, 0.4, 0.25]),
        detune: 0.2,
        cutoff: 1200.0,
        motion: 0.8,
        motion_time: 18.0,
        tide: 0.4,
        width: 0.85,
        reverb_send: 0.35,
        ..Profile::PLAIN
    },
    drift: Drift {
        motion: 0.06,
        ..STEADY
    },
    effects: &[],
};

#[cfg(test)]
mod tests {
    use crate::{
        Transport,
        instruments::{InstrumentId, testing::Player},
        test_sound::{Recording, level_at},
        time::Tempo,
    };

    /// The E on which upper harmonics of both notes of a fifth on D settle, in hertz.
    const UPPER: f64 = 1318.5;

    /// Eight bars of that fifth, once both notes are at their level.
    fn eight_bars(id: InstrumentId, tempo: Tempo, tide: f32) -> Recording {
        let mut player = Player::new(id);
        player.profile.tide = tide;
        player.music.transport = Transport::start(tempo);
        for pitch in [50, 57] {
            player.press(pitch);
        }
        let bar = 4.0 * 60_000.0 / tempo.milli_bpm() as f32;
        player.play(8.0 * bar);
        player.play(8.0 * bar)
    }

    #[test]
    fn drones_open_and_close_gently_every_four_bars() {
        for id in [InstrumentId::SlowOrgan, InstrumentId::SoftReed] {
            for tempo in [Tempo::from_bpm(60), Tempo::MAX] {
                let tide = id.definition().profile.tide;
                let [moving, still] = [tide, 0.0].map(|tide| eight_bars(id, tempo, tide));
                // How many decibels the tide adds around a bar line.
                let bar = moving.left.len() / 8;
                let lift = |bar_line: usize, level: fn(&[f32]) -> f64| {
                    let around = bar_line * bar - bar / 4..bar_line * bar + bar / 4;
                    level(&moving.left[around.clone()]) - level(&still.left[around])
                };
                let upper = |samples: &[f32]| level_at(samples, UPPER);
                let [open, between, closed] = [2, 3, 4].map(|bar_line| lift(bar_line, upper));
                assert!((3.0..5.5).contains(&open), "{id:?}: {open}");
                assert!(between.abs() < 0.6, "{id:?}: {between}");
                assert!((-5.5..-3.0).contains(&closed), "{id:?}: {closed}");
                assert!((lift(6, upper) - open).abs() < 0.6, "{id:?}");

                let power = |samples: &[f32]| {
                    let sum = samples.iter().map(|s| f64::from(s * s)).sum::<f64>();
                    10.0 * sum.log10()
                };
                for bar_line in 1..8 {
                    let louder = lift(bar_line, power);
                    assert!(louder.abs() < 1.5, "{id:?} pulses by {louder} dB");
                }
                assert!(moving.tremble() < still.tremble() + 0.002, "{id:?}");
            }
        }
    }

    /// How far the level of a held fifth moves within two minutes, in decibels, without the highest
    /// and lowest twentieth.
    fn movement(id: InstrumentId) -> f32 {
        let mut player = Player::new(id);
        for pitch in [50, 57] {
            player.press(pitch);
        }
        player.play(10.0);
        let mut levels: Vec<_> = (0..120).map(|_| player.play(1.0).loudness()).collect();
        levels.sort_by(f32::total_cmp);
        levels[114] - levels[6]
    }

    #[test]
    fn blown_bottle_comes_and_goes_without_a_quiver_in_its_breath() {
        let mut player = Player::new(InstrumentId::BlownBottle);
        for pitch in [50, 57] {
            player.press(pitch);
        }
        player.play(10.0);
        let tremble = player.play(60.0).tremble();
        let movement = movement(InstrumentId::BlownBottle);
        println!("tremble {tremble:.3}, moves by {movement:.1} dB");
        assert!(tremble < 0.01, "{tremble}");
        assert!(movement > 5.0, "{movement}");
    }

    /// How much stronger the upper partials are when the tide is open than when it is closed, in
    /// decibels.
    fn tide(id: InstrumentId) -> f64 {
        // The swells of the partials are the same with and without the tide.
        let tide = id.definition().profile.tide;
        let [moving, still] = [tide, 0.0].map(|tide| eight_bars(id, Tempo::from_bpm(60), tide));
        let lift = |second: f32| {
            let upper = |heard: &Recording| {
                let around = heard.between(second - 1.0, second + 1.0);
                level_at(&around.left, UPPER)
            };
            upper(&moving) - upper(&still)
        };
        lift(8.0) - lift(16.0)
    }

    #[test]
    fn breathing_drones_come_and_go_and_the_others_stay() {
        use InstrumentId::{BreathingOrgan, BreathingReed, SlowOrgan, SoftReed};
        for (steady, breathing) in [(SlowOrgan, BreathingOrgan), (SoftReed, BreathingReed)] {
            let [steady, moving] = [steady, breathing].map(movement);
            let tide = tide(breathing);
            println!("{steady:.1} dB steady, {moving:.1} dB breathing with a tide of {tide:.1} dB");
            assert!(steady < 6.0 && moving > 7.0);
            // The tide of the others is less than 11.
            assert!(tide > 16.0);
        }
    }
}
