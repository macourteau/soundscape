//! A key or mode that the listener picks is reached, however near the harmony already is.

mod common;

use common::{Desk, SECOND};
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
    for seed in 0..2 {
        let mut before = Engine::new(seed, free()).preview();
        for moment in 0..5 {
            // Long enough apart for the harmony to wander.
            let start = 60 + 622 * moment + 311 * u64::from(seed);
            let (_, key, mode) = *play(&mut before, start).last().expect("a plan");
            let near_modes = Mode::ALL
                .into_iter()
                .filter(|&other| (other as i8 - mode as i8).abs() == 1)
                .map(|mode| (key, mode));
            let near_keys = [5, 7, 2, 10].map(|semitones| (key.up(semitones), mode));
            // The harmony may have wandered from home. Choosing what is set already is no change.
            let home = (free().key, free().mode);
            for (key, mode) in near_modes.chain(near_keys).filter(|&near| near != home) {
                for wrap in [Change::Set, Change::Glide] {
                    let mut preview = before.clone();
                    for change in [ControlChange::Key(key), ControlChange::Mode(mode)] {
                        preview.apply(wrap(change)).expect("a valid change");
                    }
                    let later = play(&mut preview, start + 100);
                    if !later.iter().any(|&(_, k, m)| (k, m) == (key, mode)) {
                        missed.push((seed, moment, key, mode));
                    }
                }
            }
        }
    }
    assert_eq!(missed, []);
}

#[test]
fn restored_composer_and_preview_agree_on_the_way_to_a_near_mode() {
    let mut desk = Desk::new(3, free());
    desk.play(20);
    let mut preview = Engine::new(3, free()).preview();
    let mut shown = Vec::new();
    preview.advance(desk.transport.time(), &mut shown);
    let mode = ControlChange::Mode(Mode::Minor);
    preview.apply(mode).expect("a valid change");
    desk.apply(mode);
    // What a snapshot forgets on the way stays lost.
    for _ in 0..60 {
        let stored = postcard::to_allocvec(&desk.composer).expect("a composer can be stored");
        desk.composer = postcard::from_bytes(&stored).expect("a readable composer");
        desk.play(1);
    }
    preview.advance(desk.transport.time(), &mut shown);
    assert_eq!(shown, desk.events);
    let last = tonalities(&shown).pop().expect("a chord");
    assert_eq!((last.1, last.2), (PitchClass::D, Mode::Minor));
}
