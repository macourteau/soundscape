//! An engine restored from a snapshot continues exactly like one that was never interrupted.

use soundscape_engine::{
    Engine, Snapshot,
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    element::Element,
    event::TimedEvent,
    scenes::{Amount, ControlChange, LevelRange, Scene},
    time::Tempo,
};

const SECOND: usize = SAMPLE_RATE as usize / BLOCK;

fn render(engine: &mut Engine, blocks: usize) -> Vec<(StereoBlock, Vec<TimedEvent>)> {
    (0..blocks)
        .map(|_| {
            let audio = engine.render().clone();
            (audio, engine.events().to_vec())
        })
        .collect()
}

fn set_level(engine: &mut Engine, element: Element, level: u16) {
    let level = Amount::try_from(level).expect("a valid amount");
    let range = LevelRange::new(level, level).expect("a valid range");
    let change = ControlChange::Level { element, range };
    engine.apply(change).expect("a valid change");
}

/// Compares an engine restored at this moment with the engine itself, for long enough to hear the
/// next note and the repeats of the last one.
fn assert_continues_exactly(engine: &Engine, moment: &str) {
    let mut original = engine.clone();
    let mut restored = Engine::restore(&engine.snapshot()).expect("a readable snapshot");
    assert_eq!(restored.time(), engine.time());
    let original = render(&mut original, 18 * SECOND);
    let restored = render(&mut restored, 18 * SECOND);
    let difference = original.iter().zip(&restored).position(|(a, b)| a != b);
    assert_eq!(difference, None, "{moment}: first different block");
}

#[test]
fn snapshot_continues_exactly() {
    let mut engine = Engine::new(7, Scene::Everyday.controls());
    render(&mut engine, SECOND);
    assert_continues_exactly(&engine, "during an attack");
    render(&mut engine, 12 * SECOND);
    assert_continues_exactly(&engine, "in the middle of a tone");
    engine
        .apply(ControlChange::Tempo(Tempo::MAX))
        .expect("a valid change");
    render(&mut engine, SECOND);
    assert_continues_exactly(&engine, "while the tempo glides");
    set_level(&mut engine, Element::Drone, 0);
    render(&mut engine, SECOND / 4);
    assert_continues_exactly(&engine, "while an element fades out");
}

#[test]
fn snapshot_stays_below_its_size_limit() {
    let mut engine = Engine::new(7, Scene::Everyday.controls());
    render(&mut engine, 20 * SECOND);
    let size = engine.snapshot().as_bytes().len();
    assert!(size < 1_000_000, "{size} bytes");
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
    let play = |level: u16| {
        let mut engine = Engine::new(3, Scene::Everyday.controls());
        render(&mut engine, SECOND);
        for element in Element::ALL {
            set_level(&mut engine, element, level);
        }
        let blocks = render(&mut engine, 40 * SECOND).into_iter();
        blocks.flat_map(|(_, events)| events).collect::<Vec<_>>()
    };
    assert_eq!(play(1), play(1000));
}
