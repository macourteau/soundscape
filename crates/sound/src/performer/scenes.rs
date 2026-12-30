//! How loud the scenes are, and what the master has to do in them.

use soundscape_engine::{
    Composition,
    audio::{BLOCK, Rate, SAMPLE_RATE},
    element::{Element, PerElement},
    mixer::BusId,
    scenes::{Controls, Scene},
    test_sound::{Recording, each},
};

use crate::{
    Performer,
    graph::{self, Tap},
    stage::{fixed, quality},
};

/// Seconds that are played.
const SECONDS: usize = 60;

/// What is heard of a piece at these places, from its beginning.
fn play<const COUNT: usize>(
    seed: u32,
    controls: Controls,
    taps: [Tap; COUNT],
) -> [Recording; COUNT] {
    let music = Composition::new(seed, controls);
    let mut performer = Performer::with_types(
        music,
        Rate::CLOCK,
        &taps,
        graph::types,
        quality(Rate::CLOCK),
        |_| {},
    );
    let mut heard = taps.map(|_| Recording::default());
    for _ in 0..SECONDS * SAMPLE_RATE as usize / BLOCK {
        performer.render();
        for (heard, tap) in heard.iter_mut().zip(taps) {
            heard.push(performer.heard_at(tap));
        }
    }
    assert_eq!(performer.take_faults(), [""; 0]);
    heard
}

/// The part after the opening, which is quieter because it swells.
fn usual(heard: &Recording) -> Recording {
    heard.between(20.0, SECONDS as f32)
}

/// How much of the time the limiter works, and by how many decibels at most.
fn limited(output: &Recording, mix: &Recording) -> (f32, f32) {
    // Both sides get the same gain.
    let blocks = output.left.chunks(BLOCK).zip(mix.left.chunks(BLOCK));
    let power = |samples: &[f32]| samples.iter().map(|s| s * s).sum::<f32>();
    // Where there is hardly any sound, its gain says nothing.
    let blocks = blocks.filter(|(_, mix)| power(mix) > 1e-6);
    let gains = blocks.map(|(output, mix)| 10.0 * (power(output) / power(mix)).log10());
    let mut gains: Vec<_> = gains.collect();
    gains.sort_by(f32::total_cmp);
    // The usual gain is that of the master while its limiter rests.
    let usual = gains[gains.len() / 2];
    let limited = gains.partition_point(|&gain| gain < usual - 0.1);
    (limited as f32 / gains.len() as f32, gains[0] - usual)
}

#[test]
fn every_scene_is_about_as_loud_as_everyday_and_far_from_clipping() {
    let measure = |scene: Scene| {
        let [output, mix] = play(3, scene.controls(), [Tap::Out, Tap::Mix]);
        let usual = usual(&output);
        (usual.loudness(), usual.a_weighted(), mix.peak())
    };
    let everyday = measure(Scene::Everyday);
    each(Scene::ALL, |scene| {
        let (loudness, at_low_volume, peak) = measure(scene);
        println!("{scene:?}: {loudness:.1} LUFS, {at_low_volume:.1} dB(A), peak {peak:.2}");
        assert!((loudness - everyday.0).abs() < 2.0, "{scene:?}: {loudness}");
        // Deep has a bass that leads.
        let apart = if scene == Scene::Deep { 5.0 } else { 4.0 };
        let is_near = (at_low_volume - everyday.1).abs() < apart;
        assert!(is_near, "{scene:?}: {at_low_volume}");
        // Doubled, that stays below the ceiling of the limiter.
        assert!(peak < 0.44, "{scene:?}: {peak}");
    });
}

/// A scene, an element whose slider goes to its maximum or none for all of them, and a seed.
type AtMaximum = (Scene, Option<Element>, u32);

fn check_maximum(cases: &[AtMaximum]) {
    each(cases.iter().copied(), |(scene, element, seed)| {
        let mut controls = scene.controls();
        let taps = [Tap::Out, Tap::Mix];
        match element {
            Some(element) => controls.levels[element] = fixed(1000),
            None => controls.levels = PerElement::from_fn(|_| fixed(1000)),
        }
        let [output, mix] = play(seed, controls, taps);
        let (share, deepest) = limited(&output, &mix);
        let peak = mix.peak();
        let what = format!("{scene:?}, {element:?}");
        println!("{what}: peak {peak:.2}, {share:.4} of the time, up to {deepest:.1} dB");
        assert!(share < 0.02, "{what}: {share}");
        assert!(deepest > -2.0, "{what}: {deepest}");
        if element.is_none() {
            let [before, _] = play(seed, scene.controls(), taps);
            let louder = usual(&output).loudness() - usual(&before).loudness();
            println!("{what}: {louder:.1} dB louder than usual");
            assert!(louder > 4.0, "{what}: {louder}");
        }
    });
}

#[test]
fn sliders_at_their_maximum_hardly_wake_the_limiter() {
    check_maximum(&[
        (Scene::Glass, Some(Element::Drone), 1),
        (Scene::Pulse, None, 1),
    ]);
}

#[test]
#[ignore = "computes 9 minutes of music, for when the master or an instrument changes"]
fn sliders_that_make_the_highest_peaks_hardly_wake_the_limiter() {
    check_maximum(&[
        (Scene::Glass, Some(Element::Bells), 5),
        (Scene::Glass, Some(Element::Bass), 36),
        (Scene::Pulse, Some(Element::Bells), 15),
        (Scene::Pulse, Some(Element::Percussion), 24),
        (Scene::Glass, None, 7),
        (Scene::Deep, None, 3),
    ]);
}

#[test]
fn noise_of_cover_leaves_the_music_in_front() {
    let taps = [Tap::Bus(BusId::Element(Element::Noise)), Tap::Unglued];
    let heard = play(3, Scene::Cover.controls(), taps);
    let [noise, mix] = heard.map(|heard| usual(&heard).loudness());
    let below = mix - noise;
    println!("{below:.1} dB below the mix");
    // It still hides quiet sounds in the room. In Everyday it is about 20 dB below.
    assert!((7.0..14.0).contains(&below), "{below}");
}
