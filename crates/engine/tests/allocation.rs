//! The whole engine allocates no memory while it plays.

mod common;

use common::{
    amount,
    listener::{SECOND, Seen, listen},
};
use soundscape_engine::{
    Engine,
    echo::LongEcho,
    event::Event,
    scenes::{ControlChange, Scene},
};

#[test]
fn nothing_allocates_after_the_first_block() {
    // In this scene every element plays.
    let mut engine = Engine::new(4, Scene::Pulse.controls());
    let mut seen = Seen::default();
    for minute in 0..2 {
        // An engine that continues from a snapshot has to find its room again.
        engine = Engine::restore(&engine.snapshot()).expect("a readable snapshot");
        engine.render();
        let allocations = allocation_counter::measure(|| {
            for second in minute * 60..(minute + 1) * 60 {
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
        assert_eq!(allocations.count_total, 0, "minute {minute}");
    }
    seen.assert_varied();
}

#[test]
fn echoes_that_open_and_change_allocate_nothing() {
    // With this seed, all of it happens early.
    let mut engine = Engine::new(13, Scene::Everyday.controls());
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
    assert_eq!(allocations.count_total, 0);
    assert!(
        opened.min(ended).min(changed) >= 1,
        "{opened} {ended} {changed}"
    );
}
