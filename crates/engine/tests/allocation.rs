//! The whole engine allocates no memory while it plays.

mod common;

use common::listener::{SECOND, Seen, listen};
use soundscape_engine::{Engine, scenes::Scene};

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
