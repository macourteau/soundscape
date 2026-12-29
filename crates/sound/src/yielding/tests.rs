use std::f64::consts::TAU;

use super::*;
use crate::stage::RATES;

/// Lets an ear hear a tone of this level for some seconds in control steps of 128 samples.
fn play(ear: &mut SteadyEar, rate: u32, hertz: f64, level: f64, seconds: f64) {
    let peak = 10.0_f64.powf(level / 20.0);
    let turn = TAU * hertz / f64::from(rate);
    let samples: Vec<_> = (0..(seconds * f64::from(rate)) as u32)
        .map(|at| (peak * (turn * f64::from(at)).sin()) as f32)
        .collect();
    for step in samples.chunks(128) {
        ear.follow([step; 2]);
    }
}

fn ear(rate: u32) -> SteadyEar {
    SteadyEar::new(Rate::new(rate).expect("a rate in the range"))
}

#[test]
fn it_hears_the_same_at_every_rate() {
    // Halfway, where a small difference counts most. In low tones, the control step of a high rate is
    // less than a cycle long.
    for (hertz, level) in [(262.0, -36.0), (700.0, -39.0), (1_400.0, -36.0)] {
        let yielded = RATES.map(|rate| {
            let mut ear = ear(rate);
            play(&mut ear, rate, hertz, level, 3.0);
            ear.yielded
        });
        println!("{hertz} Hz at {level} dB: {yielded:.2?} dB");
        assert!((0.5..2.5).contains(&yielded[2]), "{yielded:?}");
        for (rate, other) in RATES.into_iter().zip(yielded) {
            // The lowest rate squeezes what lies high in its range.
            let most = if rate == 8_000 { 0.3 } else { 0.1 };
            assert!((other - yielded[2]).abs() < most, "{hertz} Hz: {yielded:?}");
        }
    }
}

#[test]
fn it_rests_in_silence_and_wakes_as_at_first() {
    for rate in RATES {
        let mut ear = ear(rate);
        let yielded = [0, 1].map(|_| {
            assert!(ear.ear.rests());
            play(&mut ear, rate, 700.0, -20.0, 0.2);
            let yielded = ear.yielded;
            play(&mut ear, rate, 700.0, -200.0, 5.0);
            assert!(!ear.ear.rests(), "it comes back slowly");
            play(&mut ear, rate, 700.0, -200.0, 10.0);
            yielded
        });
        let apart = (yielded[0] - yielded[1]).abs();
        assert!(yielded[0] > 2.0 && apart < 0.05, "{rate} Hz: {yielded:?}");
    }
}

#[test]
fn state_goes_on_after_it_was_stored() {
    // At this rate, a step ends within a block.
    let mut ear = ear(44_100);
    play(&mut ear, 44_100, 700.0, -39.0, 0.1);
    let stored = postcard::to_allocvec(&ear).expect("it can be stored");
    let mut restored = postcard::from_bytes(&stored).expect("it can be read");
    let yielded = [&mut ear, &mut restored].map(|ear| {
        play(ear, 44_100, 500.0, -36.0, 0.1);
        ear.yielded.to_bits()
    });
    assert_eq!(yielded[0], yielded[1]);
}
