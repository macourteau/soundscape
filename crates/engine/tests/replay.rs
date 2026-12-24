//! An engine restored from a snapshot continues exactly like one that was never interrupted.

mod common;

use common::{
    level,
    listener::{SECOND, Seen, listen},
};
use soundscape_engine::{
    Engine, Snapshot, audio::StereoBlock, element::Element, event::TimedEvent, scenes::Scene,
};

fn render(engine: &mut Engine, blocks: usize) -> Vec<(StereoBlock, Vec<TimedEvent>)> {
    (0..blocks)
        .map(|_| {
            let audio = engine.render().clone();
            (audio, engine.events().to_vec())
        })
        .collect()
}

/// Blocks between two snapshots. They fall into every phase of a note, a glide and a fade.
const INTERVALS: [usize; 6] = [1, 700, 40, 1500, 3, 333];

#[test]
fn snapshots_continue_exactly_at_any_moment() {
    // In this scene every element plays.
    let mut original = Engine::new(7, Scene::Pulse.controls());
    // Carries on from one snapshot after the other. What a snapshot forgets stays lost, so it is
    // found even if it takes minutes to be heard.
    let mut copy = original.clone();
    let mut intervals = INTERVALS.into_iter().cycle();
    let mut next_snapshot = 0;
    let mut seen = Seen::default();
    let mut largest = 0;
    for block in 0..120 * SECOND {
        if block % SECOND == 0 {
            listen(&mut original, block / SECOND);
            listen(&mut copy, block / SECOND);
        }
        if block == next_snapshot {
            let snapshot = copy.snapshot();
            // The listener keeps several outgoing instruments busy, so few get larger.
            largest = largest.max(snapshot.as_bytes().len());
            copy = Engine::restore(&snapshot).expect("a readable snapshot");
            assert!(
                copy.snapshot() == original.snapshot(),
                "state at block {block}"
            );
            next_snapshot += intervals.next().expect("they go round");
        }
        assert!(original.render() == copy.render(), "sound of block {block}");
        assert_eq!(original.events(), copy.events(), "block {block}");
        original
            .events()
            .iter()
            .for_each(|timed| seen.add(&timed.event));
    }
    seen.assert_varied();
    println!("largest snapshot: {largest} bytes");
    assert!(largest < 1_500_000, "{largest} bytes");
}

#[test]
fn snapshot_stays_below_its_size_limit() {
    let mut engine = Engine::new(7, Scene::Everyday.controls());
    render(&mut engine, 20 * SECOND);
    let size = engine.snapshot().as_bytes().len();
    assert!(size < 1_500_000, "{size} bytes");
}

#[test]
fn damaged_snapshot_is_refused() {
    let engine = Engine::new(7, Scene::Everyday.controls());
    let mut bytes = engine.snapshot().as_bytes().to_vec();
    bytes.truncate(bytes.len() / 2);
    assert!(Engine::restore(&Snapshot::from_bytes(bytes)).is_err());
}

#[test]
fn moving_a_level_changes_no_notes() {
    let play = |thousandths: u16| {
        let mut engine = Engine::new(3, Scene::Pulse.controls());
        render(&mut engine, SECOND);
        for element in Element::ALL {
            let change = level(element, thousandths);
            engine.apply(change).expect("a valid change");
        }
        let blocks = render(&mut engine, 40 * SECOND).into_iter();
        blocks.flat_map(|(_, events)| events).collect::<Vec<_>>()
    };
    assert_eq!(play(1), play(1000));
}
