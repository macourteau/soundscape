//! What a listener hears of a scene change, and of cancelling one.

#[path = "../../engine/tests/common/mod.rs"]
mod common;

use common::{amount, everything, level, listener::SECOND as BLOCKS};
use soundscape_engine::{
    Composition,
    audio::Rate,
    element::Element,
    instruments::InstrumentSet,
    scenes::{Change, ControlChange, Controls, Scene},
};
use soundscape_sound::{Performer, Quality};

fn play(seed: u32, controls: Controls) -> Performer {
    let music = Composition::new(seed, controls);
    Performer::resume(music, Rate::CLOCK, Quality::Live, |_| {})
}

/// The largest step between two samples of a stretch of the sound.
fn steepest(performer: &mut Performer, seconds: usize, last: &mut f32) -> f32 {
    let mut steepest: f32 = 0.0;
    for _ in 0..seconds * BLOCKS {
        performer.render();
        for &sample in &performer.output().left {
            steepest = steepest.max((sample - *last).abs());
            *last = sample;
        }
    }
    steepest
}

#[test]
fn scene_change_and_its_cancelling_are_smooth() {
    for seed in [2, 3] {
        let mut performer = play(seed, Scene::Everyday.controls());
        let mut last = 0.0;
        steepest(&mut performer, 5, &mut last);
        let usual = steepest(&mut performer, 15, &mut last);
        let before = performer
            .composition()
            .steering()
            .set()
            .controls
            .instruments;
        let elements = [
            Element::TunedNoise,
            Element::Drone,
            Element::Pads,
            Element::Bass,
        ];
        let playing = performer.composition().moment().expect("music").instruments;
        let mut scene = vec![level(Element::Noise, 0), ControlChange::Echo(amount(0))];
        scene.extend(elements.map(|element| {
            let others = before[element].iter().filter(|&id| !playing.contains(id));
            let allowed = others.collect();
            ControlChange::Instruments { element, allowed }
        }));
        for &change in &scene {
            performer
                .apply(Change::Glide(change))
                .expect("a valid change");
        }
        let during = steepest(&mut performer, 12, &mut last);
        let back = performer
            .composition()
            .steering()
            .before_scene_change()
            .expect("a scene change")
            .controls;
        for element in elements {
            let allowed = back.instruments[element];
            let change = ControlChange::Instruments { element, allowed };
            performer
                .apply(Change::Glide(change))
                .expect("a valid change");
        }
        let after = steepest(&mut performer, 12, &mut last);
        println!("seed {seed}: largest step {usual:.4} before, {during:.4} and {after:.4} during");
        assert!(during.max(after) < usual * 1.5);
    }
}

fn glide_to(performer: &mut Performer, controls: &Controls) {
    for change in everything(controls) {
        performer
            .apply(Change::Glide(change))
            .expect("a valid change");
    }
}

#[test]
fn every_scene_can_be_visited_and_left() {
    let mut performer = play(3, Scene::Everyday.controls());
    let mut last = 0.0;
    let mut play = |performer: &mut Performer, seconds| steepest(performer, seconds, &mut last);
    let arrived = |performer: &Performer, controls: &Controls| {
        assert_eq!(
            performer
                .composition()
                .steering()
                .current(performer.composition().time()),
            *controls
        );
        assert_eq!(
            performer.composition().steering().before_scene_change(),
            None
        );
        let instruments = performer.composition().moment().expect("music").instruments;
        for (element, &allowed) in controls.instruments.iter() {
            let theirs = InstrumentSet::all_for(element).common(instruments);
            // An element that is off keeps the instrument it had last.
            assert!(theirs.is_subset_of(allowed) || !controls.levels[element].is_on());
        }
    };

    play(&mut performer, 10);
    let mut here = play(&mut performer, 15);
    let mut before = Scene::Everyday.controls();
    let others = Scene::ALL
        .into_iter()
        .filter(|&scene| scene != Scene::Everyday);
    for scene in others.chain([Scene::Everyday]) {
        let controls = scene.controls();
        glide_to(&mut performer, &controls);
        let mut during = play(&mut performer, 12);
        let set = performer.composition().steering().before_scene_change();
        assert_eq!(set.expect("a scene change").controls, before);
        if scene == Scene::Pulse {
            // The listener thinks twice. In this scene the percussion enters.
            glide_to(&mut performer, &before);
            during = during.max(play(&mut performer, 26));
            arrived(&performer, &before);
            glide_to(&mut performer, &controls);
            during = during.max(play(&mut performer, 12));
        }
        during = during.max(play(&mut performer, 14));
        arrived(&performer, &controls);
        let there = play(&mut performer, 15);
        println!("{scene:?}: largest step {here:.4} before, {during:.4} between, {there:.4} there");
        assert!(during < here.max(there) * 1.5, "{scene:?}");
        (here, before) = (there, controls);
    }
}
