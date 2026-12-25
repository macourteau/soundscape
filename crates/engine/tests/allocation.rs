//! The whole engine allocates no memory while it plays.

mod common;

use common::{
    amount,
    listener::{SECOND, Seen, listen},
};
use soundscape_engine::{
    Engine,
    audio::{Rate, SAMPLE_RATE},
    echo::LongEcho,
    event::Event,
    scenes::{ControlChange, Scene},
};

#[test]
fn nothing_allocates_after_the_first_block() {
    assert_allocates_nothing(Rate::CLOCK, 60).assert_varied();
}

#[test]
fn nothing_allocates_at_other_rates() {
    // The listener changes each control once.
    for hertz in [8_000, 11_111, 44_100, 192_000] {
        assert_allocates_nothing(Rate::new(hertz).expect("a rate in the range"), 13);
    }
}

/// Plays two parts of some seconds each, and returns what was seen.
fn assert_allocates_nothing(rate: Rate, length: usize) -> Seen {
    // In this scene every element plays.
    let mut engine = Engine::at_rate(4, Scene::Pulse.controls(), rate);
    let mut seen = Seen::default();
    for part in 0..2 {
        // An engine that continues from a snapshot has to find its room again.
        engine = Engine::restore(&engine.snapshot()).expect("a readable snapshot");
        engine.render();
        let allocations = allocation_counter::measure(|| {
            for second in part * length..(part + 1) * length {
                listen(&mut engine, second);
                for _ in 0..SECOND {
                    engine.render();
                    engine
                        .events()
                        .iter()
                        .for_each(|timed| seen.add(&timed.event));
                }
            }
        });
        assert_eq!(allocations.count_total, 0, "part {part} at {rate:?}");
    }
    seen
}

#[test]
fn echoes_that_open_and_change_allocate_nothing() {
    for hertz in [SAMPLE_RATE, 11_111, 96_000] {
        assert_echoes_allocate_nothing(Rate::new(hertz).expect("a rate in the range"));
    }
}

fn assert_echoes_allocate_nothing(rate: Rate) {
    // With this seed, all of it happens early.
    let mut engine = Engine::at_rate(13, Scene::Everyday.controls(), rate);
    // Both happen often then.
    for change in [ControlChange::Temperature, ControlChange::Eventfulness] {
        engine.apply(change(amount(1000))).expect("a valid change");
    }
    engine.render();
    let (mut opened, mut ended, mut changed) = (0, 0, 0);
    let allocations = allocation_counter::measure(|| {
        for _ in 0..110 * SECOND {
            engine.render();
            for timed in engine.events() {
                match timed.event {
                    Event::LongEcho(LongEcho::Opens { .. }) => opened += 1,
                    Event::LongEcho(LongEcho::Ends) => ended += 1,
                    Event::ShortEcho(_) => changed += 1,
                    _ => {}
                }
            }
        }
    });
    assert_eq!(allocations.count_total, 0, "{rate:?}");
    assert!(
        opened.min(ended).min(changed) >= 1,
        "{opened} {ended} {changed}"
    );
}
