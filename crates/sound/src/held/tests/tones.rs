//! Drones and pads, and what all held notes have in common.

use std::array;

use soundscape_engine::{
    Transport,
    element::Element,
    instruments::{InstrumentId, Profile},
    test_sound::{Recording, each, level_at},
    time::Tempo,
};

use super::{Solo, held, hertz, of, range, steady};

/// How far the loudness of a minute usually moves within five seconds, in decibels.
fn movement(heard: &Recording) -> f32 {
    const MOMENT: f32 = 0.4;
    let mut ranges: [f32; 12] = array::from_fn(|stretch| {
        let start = stretch as f32 * 5.0;
        let moments: [f32; 12] = array::from_fn(|moment| {
            let start = start + moment as f32 * MOMENT;
            heard.between(start, start + MOMENT).loudness()
        });
        range(&moments)
    });
    ranges.sort_by(f32::total_cmp);
    ranges[ranges.len() / 2]
}

#[test]
fn held_notes_are_equally_loud_and_as_steady_on_one_speaker() {
    each(steady(), |id| {
        let definition = id.definition();
        let [usual, low, high] = [0.0, -1.0, 1.0].map(|place| {
            let profile = definition.profile.drifted(&definition.drift, |_, _| place);
            let mut solo = Solo::playing_as(id, &profile);
            solo.settle();
            solo.play(60.0)
        });
        let tremble = [&usual, &low, &high].map(Recording::tremble);
        let tremble = tremble.into_iter().fold(0.0, f64::max);
        let [both, one] = [&usual, &usual.mono()].map(movement);
        let [usual, low, high] = [usual, low, high].map(|heard| heard.loudness());
        println!(
            "{id:?}: {usual:.1} LUFS, with its drift {:+.1} and {:+.1}, tremble {tremble:.3}, \
             moves by {both:.1} dB on two speakers and {one:.1} on one",
            low - usual,
            high - usual
        );
        assert!((-24.5..-21.5).contains(&usual), "{id:?}: {usual} LUFS");
        for loudness in [low, high] {
            let louder = loudness - usual;
            assert!(louder.abs() < 1.5, "{id:?}: {louder} dB");
        }
        assert!(tremble < 0.03, "{id:?}: {tremble}");
        // The two sides of noise differ by chance, so one speaker shows more of its waves.
        if matches!(definition.element, Element::Pads | Element::Drone) {
            assert!(one < both + 1.0, "{id:?}: {both} {one}");
        }
    });
}

/// The voices of a unison are on both sides, and one speaker adds the sides.
#[test]
fn chords_of_pads_lose_little_on_one_speaker() {
    each(of(Element::Pads), |id| {
        let mut solo = Solo::playing(id);
        // An open filter brings out the upper partials.
        solo.brightness = 0.8;
        solo.settle();
        let heard = solo.play(60.0);
        let lost = heard.loudness() - heard.mono().loudness();
        println!("{id:?}: {lost:.2} dB less on one speaker");
        assert!(lost < 1.5, "{id:?}: {lost} dB");
    });
}

#[test]
fn notes_fade_in_and_out_and_leave_silence() {
    /// Seconds after its release in which every held note must be silent.
    const TAIL: f32 = 25.0;
    each(steady(), |id| {
        let mut solo = Solo::playing(id);
        let Profile {
            attack, release, ..
        } = solo.profile;
        let start = solo.play(attack * 0.05).peak();
        let full = solo.play(attack * 2.0).peak();
        println!("{id:?} starts at {:.2} of its height", start / full);
        assert!(start < full * 0.2, "{id:?} starts at {start} of {full}");
        solo.release_all();
        solo.play(release);
        let tail = solo.play(0.1).peak();
        println!("{id:?} ends at {:.3}", tail / full);
        assert!(tail < full * 0.05, "{id:?} still at {tail} of {full}");
        // An export waits for silence.
        solo.play(TAIL - release);
        let rest = solo.play(0.1).peak();
        assert!(rest < 1e-5, "{id:?} still sounds after {TAIL} s: {rest}");
    });
}

#[test]
fn tones_never_tremble() {
    let tones = [
        Element::Drone,
        Element::Pads,
        Element::Bass,
        Element::TunedNoise,
    ];
    let tones = tones.into_iter().flat_map(of).filter(|id| {
        let profile = &id.definition().profile;
        // Air is steady enough as a whole, which another test checks.
        let is_air =
            id.definition().element == Element::TunedNoise && profile.partials[0].is_heard();
        profile.sustain > 0.0 && !is_air
    });
    each(tones, |id| {
        let mut solo = Solo::new(id);
        solo.press(57);
        solo.settle();
        // Breath moves a little by chance, which evens out in a longer stretch.
        let (seconds, limit) = if solo.profile.air > 0.0 {
            (60.0, 0.03)
        } else {
            (20.0, 0.02)
        };
        let depth = solo.play(seconds).tremble();
        println!("{id:?}: {depth:.3}");
        assert!(depth < limit, "{id:?}: {depth}");
    });
}

#[test]
fn upper_harmonics_of_a_chord_do_not_flutter() {
    // Harmonics of different notes that nearly meet, as those of a fifth do, beat against each
    // other. High notes and an open filter bring that out.
    let chords = held().flat_map(|id| {
        let chords: &[&[u8]] = match id.definition().element {
            Element::Pads => &[&[50, 55, 64, 69], &[50, 59, 64, 69]],
            Element::Drone => &[&[59, 66]],
            _ => &[],
        };
        chords.iter().map(move |chord| (id, *chord))
    });
    each(chords, |(id, chord)| {
        let mut solo = Solo::with(id, &id.definition().profile, 0.8);
        for &pitch in chord {
            solo.press(pitch);
        }
        solo.settle();
        let depth = solo.play(20.0).flutter();
        println!("{id:?} {chord:?}: {depth:.3}");
        assert!(depth < 0.03, "{id:?} {chord:?}: {depth}");
    });
}

#[test]
fn extreme_settings_stay_bounded() {
    each(held(), |id| {
        for brightness in [0.0, 1.0] {
            let mut solo = Solo::with(id, &id.definition().profile, brightness);
            for round in 0..3 {
                // More notes than voices, from the bottom to the top of the keyboard.
                for pitch in (0..127).step_by(9) {
                    solo.press(pitch);
                }
                let peak = solo.play(2.0).peak();
                assert!(peak < 2.5, "{id:?}, round {round}: {peak}");
            }
        }
    });
}

#[test]
fn pads_are_equally_loud_at_a_low_volume_too() {
    // By a meter that counts the lows for more, they are by the test of all held notes.
    let levels: Vec<_> = of(Element::Pads)
        .map(|id| {
            let mut solo = Solo::playing(id);
            solo.settle();
            (id, solo.play(60.0).a_weighted())
        })
        .collect();
    let mean = levels.iter().map(|(_, level)| level).sum::<f32>() / levels.len() as f32;
    println!("{levels:.1?}, mean {mean:.1}");
    assert!(
        levels.iter().all(|(_, level)| (level - mean).abs() < 1.0),
        "{levels:.1?}"
    );
}

#[test]
fn breath_of_the_flutes_does_not_make_their_tones_waver() {
    for pitch in [55, 60, 69] {
        let mut solo = Solo::new(InstrumentId::BreathFlutes);
        solo.press(pitch);
        solo.play(8.0);
        let heard = solo.play(60.0);
        let waver = [1.0, 2.0, 3.0].map(|partial| heard.waver(partial * hertz(pitch)));
        println!("{pitch}: {waver:.3?}");
        // The ear begins to notice at 3 to 4%.
        assert!(
            waver.iter().all(|&depth| depth < 0.03),
            "{pitch}: {waver:?}"
        );
    }
}

/// The E on which upper harmonics of both notes of a fifth on D settle, in hertz.
const UPPER: f64 = 1318.5;

/// Eight bars of that fifth, once both notes are at their level.
fn eight_bars(id: InstrumentId, tempo: Tempo, tide: f32) -> Recording {
    let mut profile = id.definition().profile;
    profile.tide = tide;
    let mut solo = Solo::playing_as(id, &profile);
    (solo.tempo, solo.now) = (tempo, Transport::start(tempo));
    let bar = 4.0 * 60_000.0 / tempo.milli_bpm() as f32;
    solo.play(8.0 * bar);
    solo.play(8.0 * bar)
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
            println!("{id:?}: {open:.1} dB open, {between:.1} between, {closed:.1} closed");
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
                assert!(louder.abs() < 1.8, "{id:?} pulses by {louder} dB");
            }
            assert!(moving.tremble() < still.tremble() + 0.002, "{id:?}");
        }
    }
}

/// How far the level of a held fifth moves within two minutes, in decibels, without the highest and
/// lowest twentieth.
fn swelling(id: InstrumentId) -> f32 {
    let mut solo = Solo::playing(id);
    solo.play(10.0);
    let mut levels: Vec<_> = (0..120).map(|_| solo.play(1.0).loudness()).collect();
    levels.sort_by(f32::total_cmp);
    levels[114] - levels[6]
}

#[test]
fn blown_bottle_comes_and_goes_without_a_quiver_in_its_breath() {
    let mut solo = Solo::playing(InstrumentId::BlownBottle);
    solo.play(10.0);
    let tremble = solo.play(60.0).tremble();
    let movement = swelling(InstrumentId::BlownBottle);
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
        let [steady, moving] = [steady, breathing].map(swelling);
        let tide = tide(breathing);
        println!("{steady:.1} dB steady, {moving:.1} dB breathing with a tide of {tide:.1} dB");
        assert!(steady < 6.0 && moving > 7.0);
        // The tide of the others is less than 11.
        assert!(tide > 16.0);
    }
}
