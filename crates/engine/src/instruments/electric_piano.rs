//! An electric piano with tines, modelled after how the real one works.
//!
//! A soft hammer strikes a thin steel tine that is one half of a tuning fork. The other half, a
//! heavy bar, makes it ring for long. Next to its note the tine has a second tone 7.3 times as high,
//! which dies quickly. It swings in front of a magnetic pickup, and that decides most of the sound:
//! see [`Pickup`](crate::dsp::Pickup).

use super::{Definition, Profile, leads::STRUCK, struck::ringing};
use crate::element::Element;

/// The electric piano, set up warm: the tines rest further from the middle of their pickups than in
/// the instrument that was measured, so only strong strokes bark.
pub(super) const ELECTRIC_PIANO: Definition = Definition {
    element: Element::Leads,
    profile: Profile {
        level: 0.164,
        attack: 0.014,
        partials: ringing(&[
            // The fork as a whole. Its damping follows the measured Q of real tines.
            (1.0, 1.0, 0.95),
            // The bar by itself, as a soft thump under the stroke.
            (0.4, 0.12, 40.0),
            // The upper tones of a tine that carries a tuning spring of a sixth of its weight.
            (7.3, 1.2, 14.0),
            (21.3, 0.8, 40.0),
        ]),
        detune: 0.3,
        drive: 0.42,
        offset: 0.27,
        tolerance: 0.6,
        damper: 1.2,
        cutoff: 700.0,
        motion: 0.3,
        motion_time: 12.0,
        width: 0.25,
        reverb_send: 0.45,
        echo_send: 0.45,
        ..Profile::PLAIN
    },
    drift: STRUCK,
    effects: &[],
};

#[cfg(test)]
mod tests {
    use super::super::{InstrumentId, testing::Player};
    use crate::{
        audio::Rate,
        harmony::Pitch,
        music::Music,
        test_sound::{Recording, each, level_at},
    };

    const A4: u8 = 69;

    fn player() -> Player {
        Player::new(InstrumentId::ElectricPiano)
    }

    /// A player whose keys are all alike and whose tones are single, for comparing with formulas.
    fn plain() -> Player {
        let mut player = player();
        player.profile.tolerance = 0.0;
        player.profile.detune = 0.0;
        player.profile.motion = 0.0;
        player
    }

    fn hertz(pitch: u8) -> f64 {
        Music::default().frequency(Pitch(pitch))
    }

    fn decibels(ratio: f32) -> f32 {
        20.0 * ratio.log10()
    }

    /// Level of a harmonic against the note, in decibels.
    fn harmonic(heard: &Recording, pitch: u8, number: f64) -> f32 {
        decibels(heard.amplitude(hertz(pitch) * number) / heard.amplitude(hertz(pitch)))
    }

    #[test]
    fn soft_strokes_are_nearly_pure_and_hard_ones_bark() {
        let strokes = [30, 60, 96, 127].map(|velocity| {
            let mut player = plain();
            player.strike(A4, velocity);
            player.play(0.03);
            let early = player.play(0.2);
            player.play(0.77);
            let late = player.play(0.2);
            [2.0, 3.0].map(|number| [&early, &late].map(|heard| harmonic(heard, A4, number)))
        });
        println!("second and third harmonic, early and after a second: {strokes:.1?}");
        let second = strokes.map(|[[early, _], _]| early);
        assert!(second[0] < -24.0, "{second:?}");
        assert!((-13.0..-6.0).contains(&second[2]), "{second:?}");
        assert!(second[3] > -6.0, "{second:?}");
        for [[second, second_late], [third, third_late]] in strokes {
            // In the measured instrument the second harmonic loses 7 to 10 dB against the note in a
            // second, and the third 13 to 17.
            assert!((5.0..11.0).contains(&(second - second_late)));
            assert!((10.0..20.0).contains(&(third - third_late)));
            assert!(third < second - 5.0);
        }
    }

    #[test]
    fn notes_ring_as_long_as_those_of_a_measured_instrument() {
        /// Pitch and Q of five keys an octave apart and four around C4: Shear, "The
        /// Electromagnetically Sustained Rhodes Piano" (2011), tables 2.1 and 5.1.
        const MEASURED: [(u8, f32); 8] = [
            (51, 731.0),
            (59, 1101.0),
            (60, 1238.0),
            (61, 1040.0),
            (62, 1156.0),
            (63, 1520.0),
            (75, 2175.0),
            (87, 1761.0),
        ];
        let mut apart = 0.0;
        for (pitch, q) in MEASURED {
            let mut player = plain();
            // Without the pickup, which holds the note back at first.
            player.profile.drive = 0.0;
            player.press(pitch);
            player.play(0.5);
            let [first, second] = [0; 2].map(|_| player.play(0.5).amplitude(hertz(pitch)));
            let damping = (first / second).ln() / 0.5;
            let measured = std::f32::consts::PI * hertz(pitch) as f32 / q;
            println!("{pitch}: {damping:.2} nepers per second instead of {measured:.2}");
            assert!((0.5..1.6).contains(&(damping / measured)), "{pitch}");
            apart += (damping / measured).ln();
        }
        assert!((apart / MEASURED.len() as f32).abs() < 0.15, "{apart}");
    }

    #[test]
    fn upper_tone_of_the_tine_is_part_of_the_attack_only() {
        // A real C4 has it at 1.95 kHz, 7.4 times the note, for about half a second. The soft hammer
        // reaches it less in high keys, where it would lie above 4 kHz.
        for pitch in [60, 67, 74, 79] {
            let mut player = plain();
            player.press(pitch);
            let upper = |heard: &Recording| harmonic(heard, pitch, f64::from(7.3_f32));
            let strike = upper(&player.play(0.1));
            player.play(0.3);
            let later = upper(&player.play(0.1));
            println!("{pitch}: {strike:.1} dB, then {later:.1}");
            assert!((-40.0..-20.0).contains(&strike), "{pitch}: {strike}");
            assert!(later < strike - 30.0, "{pitch}: {later}");
        }
    }

    #[test]
    fn hardest_strokes_do_not_fold_back() {
        let keys = [60, 67, 74, 79, 86, 96].map(|pitch| (pitch, Rate::CLOCK));
        let low = Rate::new(Rate::LOWEST).expect("a rate in the range");
        let keys = keys.into_iter().chain([(60, low), (67, low), (74, low)]);
        each(keys, |(pitch, rate)| {
            let mut player = plain().at_rate(rate);
            player.profile.brightness = 1.0;
            player.strike(pitch, 127);
            let heard = player.play(1.0).left;
            let (hertz, rate_hertz) = (hertz(pitch), f64::from(rate.hertz()));
            // As if the sound were at the usual rate.
            let level = |hertz| level_at(&heard, hertz * 48_000.0 / rate_hertz);
            let first = (rate_hertz / 2.0 / hertz) as u32 + 1;
            let folded = (first..first + 4)
                .map(|number| level(rate_hertz - hertz * f64::from(number)) - level(hertz))
                .fold(f64::MIN, f64::max);
            println!("{pitch} at {rate:?}: {folded:.1} dB");
            let limit = if rate.is_clock() { -65.0 } else { -40.0 };
            assert!(folded < limit, "{pitch} at {rate:?}: {folded} dB");
        });
    }

    #[test]
    fn nothing_wavers_in_notes_or_chords() {
        let single = [60, 64, 69, 74, 79].map(|pitch| vec![pitch]);
        let chords = [
            vec![60, 67],
            vec![62, 69, 74],
            vec![64, 69, 74, 79],
            vec![67, 71, 74, 79],
        ];
        each(single.iter().chain(&chords), |notes| {
            let mut player = player();
            for &pitch in notes {
                player.strike(pitch, 108);
            }
            player.play(0.5);
            let heard = player.play(8.2);
            for heard in [&heard, &heard.swapped(), &heard.mono()] {
                let depth = heard.waver(hertz(notes[0]));
                assert!(depth < 0.02, "{notes:?}: {depth}");
                let flutter = heard.between(0.0, 4.0).flutter();
                assert!(flutter < 0.05, "{notes:?}: {flutter}");
            }
        });
    }

    #[test]
    fn one_speaker_loses_nothing() {
        each(60..=79, |pitch| {
            let mut player = player();
            // Its place between the speakers makes no difference to one: see the next test.
            player.profile.motion = 0.0;
            player.press(pitch);
            player.play(0.1);
            for second in 0..6 {
                let heard = player.play(0.5);
                for number in [1.0, 2.0, 3.0] {
                    let hertz = hertz(pitch) * number;
                    let [left, right, one] = [&heard, &heard.swapped(), &heard.mono()]
                        .map(|heard| heard.amplitude(hertz));
                    let both = (left * left + right * right).sqrt() / 2.0_f32.sqrt();
                    let lost = decibels(one / both);
                    assert!(lost > -0.5, "{pitch}, {second}, {number}: {lost} dB");
                }
            }
        });
    }

    #[test]
    fn sound_moves_slowly_from_side_to_side_but_not_on_one_speaker() {
        let mut moving = player();
        moving.profile.partials[0].damping = 0.0;
        let mut still = moving.clone();
        still.profile.motion = 0.0;
        let [moving, still] = [&mut moving, &mut still].map(|player| {
            player.press(A4);
            player.play(20.0)
        });
        let [one, expected] = [&moving, &still].map(Recording::mono);
        let apart = one.left.iter().zip(&expected.left);
        let apart = apart.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(apart < 1e-6, "{apart}");

        let balance = |heard: &Recording, part: usize| {
            let start = part as f32 * 0.25;
            let part = heard.between(start, start + 0.25);
            decibels(part.amplitude(hertz(A4)) / part.swapped().amplitude(hertz(A4)))
        };
        let leaning: Vec<_> = (0..79)
            .map(|part| balance(&moving, part) - balance(&still, part))
            .collect();
        let low = leaning.iter().copied().fold(0.0, f32::min);
        let high = leaning.iter().copied().fold(0.0, f32::max);
        println!("leans from {low:.1} to {high:.1} dB");
        assert!((4.0..11.0).contains(&(high - low)), "{low} {high}");
        let steps = leaning.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        let step = steps.fold(0.0, f32::max);
        assert!(step < 0.6, "{step} dB in a quarter of a second");
    }

    #[test]
    fn damper_lets_a_released_note_fade_sooner_without_a_click() {
        let mut held = player();
        held.press(A4);
        held.play(1.0);
        let mut released = held.clone();
        released.release(70);
        assert_eq!(released.clone().play(0.5), held.clone().play(0.5));
        released.release(A4);
        released.release(A4);
        let [kept, damped] = [&mut held, &mut released].map(|player| {
            let first = player.play(0.05);
            player.play(0.95);
            [first.sharpest_bend(), player.play(0.1).amplitude(hertz(A4))]
        });
        assert!(damped[0] < kept[0] * 1.02, "{damped:?} {kept:?}");
        let sooner = decibels(kept[1] / damped[1]);
        assert!((8.0..13.0).contains(&sooner), "{sooner} dB");
    }

    #[test]
    fn neighbouring_keys_differ_a_little_and_each_stays_the_same() {
        let color = |pitch: u8| {
            let mut player = player();
            player.press(pitch);
            player.play(0.05);
            let heard = player.play(0.4);
            [harmonic(&heard, pitch, 2.0), heard.loudest()]
        };
        let keys: Vec<_> = (60..=79).map(color).collect();
        println!("{keys:.1?}");
        let steps = keys.windows(2).map(|pair| (pair[1][0] - pair[0][0]).abs());
        let typical = steps.sum::<f32>() / 19.0;
        assert!((0.7..3.0).contains(&typical), "{typical} dB");
        assert_eq!(color(A4), color(A4));
        let mut loudness: Vec<_> = keys.iter().map(|key| key[1]).collect();
        loudness.sort_by(f32::total_cmp);
        let range = loudness[19] - loudness[0];
        assert!(range < 5.0, "{range} dB between keys");
    }
}
