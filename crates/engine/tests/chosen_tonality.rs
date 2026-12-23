//! A key or mode that the listener picks is reached, however near the harmony already is.

mod common;

use common::{SECOND, listener};
use soundscape_engine::{
    Engine,
    composer::Preview,
    event::{Event, TimedEvent},
    harmony::{Mode, PitchClass},
    scenes::{Change, ControlChange, Controls, Scene},
    time::SampleTime,
};

/// Everyday, where key and mode may both change.
fn free() -> Controls {
    let mut controls = Scene::Everyday.controls();
    controls.key_may_change = true;
    controls
}

fn tonalities(events: &[TimedEvent]) -> Vec<(u64, PitchClass, Mode)> {
    let plans = events.iter().filter_map(|timed| match timed.event {
        Event::Harmony(plan) => Some((timed.time.0 / SECOND, plan.key, plan.mode)),
        _ => None,
    });
    plans.collect()
}

/// Lets the preview play to a second and returns the tonalities on the way.
fn play(preview: &mut Preview, second: u64) -> Vec<(u64, PitchClass, Mode)> {
    let mut events = Vec::new();
    preview.advance(SampleTime(second * SECOND), &mut events);
    tonalities(&events)
}

#[test]
fn every_choice_near_the_present_tonality_is_reached() {
    let mut missed = Vec::new();
    for wrap in [Change::Set, Change::Glide] {
        for seed in 0..10 {
            let start = 60 + 311 * u64::from(seed);
            let mut before = Engine::new(seed, free()).preview();
            let (_, key, mode) = *play(&mut before, start).last().expect("a plan");
            let near_modes = Mode::ALL
                .into_iter()
                .filter(|&other| (other as i8 - mode as i8).abs() == 1)
                .map(|mode| (key, mode));
            let near_keys = [5, 7, 2, 10].map(|semitones| (key.up(semitones), mode));
            // The harmony may have wandered from home. Choosing what is set already is no change.
            let home = (free().key, free().mode);
            for (key, mode) in near_modes.chain(near_keys).filter(|&near| near != home) {
                let mut preview = before.clone();
                for change in [ControlChange::Key(key), ControlChange::Mode(mode)] {
                    preview.apply(wrap(change)).expect("a valid change");
                }
                let later = play(&mut preview, start + 100);
                if !later.iter().any(|&(_, k, m)| (k, m) == (key, mode)) {
                    missed.push((seed, key, mode));
                }
            }
        }
    }
    assert_eq!(missed, []);
}

#[test]
fn restored_engine_and_preview_agree_on_the_way_to_a_near_mode() {
    let mut engine = Engine::new(3, free());
    let blocks = |seconds: usize| seconds * listener::SECOND;
    for _ in 0..blocks(20) {
        engine.render();
    }
    let mode = ControlChange::Mode(Mode::Minor);
    engine.apply(mode).expect("a valid change");
    engine.render();
    let mut restored = Engine::restore(&engine.snapshot()).expect("a readable snapshot");
    let mut preview = restored.preview();
    let mut played = Vec::new();
    for _ in 0..blocks(60) {
        restored.render();
        played.extend_from_slice(restored.events());
    }
    let mut shown = Vec::new();
    preview.advance(restored.time(), &mut shown);
    assert_eq!(shown, played);
    let last = tonalities(&played).pop().expect("a chord");
    assert_eq!((last.1, last.2), (PitchClass::D, Mode::Minor));
}
