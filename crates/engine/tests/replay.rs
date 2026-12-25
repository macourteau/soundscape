//! An engine restored from a snapshot continues exactly like one that was never interrupted.

mod common;

use common::listener::{SECOND, Seen, listen};
use soundscape_engine::{Engine, Snapshot, audio::Rate, scenes::Scene};

/// Blocks between two snapshots. They fall into every phase of a note, a glide and a fade.
const INTERVALS: [usize; 6] = [1, 700, 40, 1500, 3, 333];

#[test]
fn snapshots_continue_exactly_at_any_moment() {
    assert_continues_exactly(Rate::CLOCK, 120).assert_varied();
}

#[test]
fn snapshots_continue_exactly_at_other_rates() {
    // The listener changes each control once.
    for hertz in [8_000, 11_111, 44_100, 192_000] {
        assert_continues_exactly(Rate::new(hertz).expect("a rate in the range"), 25);
    }
}

/// Plays for some seconds, and returns what was seen.
fn assert_continues_exactly(rate: Rate, length: usize) -> Seen {
    // In this scene every element plays.
    let mut original = Engine::at_rate(7, Scene::Pulse.controls(), rate);
    // Carries on from one snapshot after the other. What a snapshot forgets stays lost, so it is
    // found even if it takes minutes to be heard.
    let mut copy = original.clone();
    let mut intervals = INTERVALS.into_iter().cycle();
    let mut next_snapshot = 0;
    let mut seen = Seen::default();
    let mut largest = 0;
    for block in 0..length * SECOND {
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
    println!("largest snapshot at {rate:?}: {largest} bytes");
    assert!(largest < 1_500_000, "{largest} bytes");
    seen
}

#[test]
fn damaged_snapshot_is_refused() {
    let engine = Engine::new(7, Scene::Everyday.controls());
    let mut bytes = engine.snapshot().as_bytes().to_vec();
    bytes.truncate(bytes.len() / 2);
    assert!(Engine::restore(&Snapshot::from_bytes(bytes)).is_err());
}
