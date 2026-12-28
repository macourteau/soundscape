//! The music can be played without its sound, and goes on exactly from its stored state.

mod common;

use common::listener::{SECOND, change, listen};
use soundscape_engine::{
    Composition, Engine, Snapshot, echo::LongEcho, event::Event, scenes::Scene,
};

/// Blocks between two moments at which the state is stored. They fall into every phase of a note, a
/// figure and a scene change.
const INTERVALS: [usize; 6] = [1, 700, 40, 1500, 3, 333];

/// What can be under way when the state is stored.
#[derive(Debug, Default)]
struct UnderWay {
    morphs: usize,
    open_phrases: usize,
    closed_phrases: usize,
    scene_changes: usize,
}

impl UnderWay {
    fn add(&mut self, music: &Composition) {
        let events = music.playing().events(music.time());
        let has = |is: fn(&Event) -> bool| usize::from(events.iter().any(|timed| is(&timed.event)));
        let closes = has(|event| matches!(event, Event::LongEcho(LongEcho::Closes)));
        self.morphs += has(|event| matches!(event, Event::Instrument { gradual: true, .. }));
        self.closed_phrases += closes;
        self.open_phrases +=
            has(|event| matches!(event, Event::LongEcho(LongEcho::Opens { .. }))) - closes;
        self.scene_changes += usize::from(music.steering().before_scene_change().is_some());
    }
}

/// Plays music beside a copy that is stored and read again and again.
fn assert_goes_on(mut original: Composition, blocks: usize, is_listening: bool) -> UnderWay {
    // What the state forgets stays lost, so it is found even if it takes minutes to matter.
    let mut copy = original.clone();
    let mut intervals = INTERVALS.into_iter().cycle();
    let mut next = 0;
    let (mut under_way, mut largest) = (UnderWay::default(), 0);
    for block in 0..blocks {
        if is_listening && block % SECOND == 0 {
            let change = change(original.moment(), block / SECOND);
            original.apply(change).expect("a valid change");
            copy.apply(change).expect("a valid change");
        }
        if block == next {
            let stored = postcard::to_allocvec(&copy.snapshot()).expect("a snapshot can be stored");
            largest = largest.max(stored.len());
            let snapshot: Snapshot = postcard::from_bytes(&stored).expect("a stored snapshot");
            copy = Composition::restore(&snapshot).expect("a readable snapshot");
            let time = original.time();
            let in_force = original.playing().events(time);
            assert_eq!(copy.playing().events(time), in_force, "block {block}");
            under_way.add(&copy);
            next += intervals.next().expect("they go round");
        }
        assert_eq!(copy.write(), original.write(), "block {block}");
    }
    println!("{under_way:?}, at most {largest} bytes");
    // An hour of the past holds hundreds of these.
    assert!(largest < 2_000, "{largest} bytes");
    under_way
}

#[test]
fn every_scene_goes_on_exactly_while_the_listener_changes_everything() {
    for scene in Scene::ALL {
        let music = Composition::new(7, scene.controls());
        let under_way = assert_goes_on(music, 300 * SECOND, true);
        assert!(under_way.scene_changes > 10, "{scene:?}: {under_way:?}");
    }
}

#[test]
fn music_goes_on_exactly_when_nobody_changes_it() {
    let mut all = UnderWay::default();
    for (scene, seed) in Scene::ALL.into_iter().zip(1..) {
        let music = Composition::new(seed, scene.controls());
        let under_way = assert_goes_on(music, 45 * 60 * SECOND, false);
        all.morphs += under_way.morphs;
        all.open_phrases += under_way.open_phrases;
        all.closed_phrases += under_way.closed_phrases;
    }
    let least = all.morphs.min(all.open_phrases).min(all.closed_phrases);
    assert!(least >= 10, "{all:?}");
}

#[test]
fn damaged_snapshot_is_refused() {
    let music = Composition::new(7, Scene::Everyday.controls());
    let stored = postcard::to_allocvec(&music).expect("music can be stored");
    let half = &stored[..stored.len() / 2];
    let bytes = postcard::to_allocvec(half).expect("bytes can be stored");
    let snapshot: Snapshot = postcard::from_bytes(&bytes).expect("a snapshot of these bytes");
    assert!(Composition::restore(&snapshot).is_err());
}

#[test]
fn engine_plays_exactly_this_music() {
    let mut engine = Engine::new(7, Scene::Pulse.controls());
    let mut music = Composition::new(7, Scene::Pulse.controls());
    for block in 0..60 * SECOND {
        if block % SECOND == 0 {
            let change = change(music.moment(), block / SECOND);
            music.apply(change).expect("a valid change");
            listen(&mut engine, block / SECOND);
        }
        engine.render();
        let block = music.write();
        assert_eq!(engine.events(), block.events);
        assert_eq!(engine.transport(), block.start.after_block());
        let now = block.start.time();
        assert_eq!(engine.steering().current(now), block.controls);
    }
}
