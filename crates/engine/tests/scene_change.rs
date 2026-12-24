//! What a listener hears of a scene change, and of cancelling one.

mod common;

use common::{SECOND, Transcript, amount, everything, listener};
use soundscape_engine::{
    Engine,
    element::Element,
    event::{Event, TimedEvent},
    instruments::{InstrumentId, InstrumentSet},
    scenes::{Change, ControlChange, Controls, LevelRange, Scene},
    time::{SampleTime, Tempo},
};

fn level(element: Element, low: u16, high: u16) -> ControlChange {
    let range = LevelRange::new(amount(low), amount(high)).expect("a valid range");
    ControlChange::Level { element, range }
}

fn allow(element: Element, instruments: &[InstrumentId]) -> ControlChange {
    let allowed = instruments.iter().copied().collect();
    ControlChange::Instruments { element, allowed }
}

/// The seconds at which the listener changes the scene, and at which that is over.
const START: u64 = 30;
const END: u64 = START + 25;

/// The events of the music with changes at these seconds, without its sound.
fn play(seed: u32, seconds: u64, changes: &[(u64, Vec<ControlChange>)]) -> Vec<TimedEvent> {
    let mut preview = Engine::new(seed, Scene::Everyday.controls()).preview();
    let mut events = Vec::new();
    for (time, changes) in changes {
        preview.advance(SampleTime(time * SECOND), &mut events);
        for &change in changes {
            preview
                .apply(Change::Glide(change))
                .expect("a valid change");
        }
    }
    preview.advance(SampleTime(seconds * SECOND), &mut events);
    events
}

/// The instrument that an element has at a time.
fn instrument(events: &[TimedEvent], element: Element, second: u64) -> InstrumentId {
    let before = events
        .iter()
        .filter(|timed| timed.time.0 <= second * SECOND);
    let mut theirs = before.filter_map(|timed| match timed.event {
        Event::Instrument {
            element: other,
            instrument,
            ..
        } if other == element => Some(instrument),
        _ => None,
    });
    theirs.next_back().expect("an instrument")
}

#[test]
fn levels_of_a_scene_change_no_notes() {
    let scene = |loud: bool| {
        let high = if loud { 900 } else { 2 };
        let elements = Element::ALL.into_iter();
        let mut changes: Vec<_> = elements
            .filter(|&element| element != Element::Drone && element != Element::Percussion)
            .map(|element| level(element, 0, high))
            .collect();
        changes.push(level(Element::Drone, 0, 0));
        changes.push(ControlChange::Tempo(Tempo::MAX));
        vec![(START, changes)]
    };
    let quiet = play(1, 120, &scene(false));
    assert_eq!(quiet, play(1, 120, &scene(true)));
    assert_ne!(quiet, play(1, 120, &[]));
}

#[test]
fn element_that_leaves_plays_until_it_is_gone() {
    let off = level(Element::Drone, 0, 0);
    let back = level(Element::Drone, 400, 600);
    let changes = [(START, vec![off]), (100, vec![back])];
    let drone: Vec<_> = Transcript::new(&play(1, 200, &changes), SampleTime(200 * SECOND))
        .of(Element::Drone)
        .copied()
        .collect();
    let sounds = |second: u64| {
        let time = second * SECOND;
        drone
            .iter()
            .any(|note| note.start <= time && time < note.end)
    };
    assert!(sounds(START + 5) && sounds(END - 1));
    assert!(!sounds(END + 1) && !sounds(99));
    assert!(
        sounds(101),
        "an element that enters is there at once, from silence"
    );
}

#[test]
fn excluded_instruments_go_and_cancelling_brings_them_back() {
    for seed in 0..12 {
        let elements = [Element::TunedNoise, Element::Pads, Element::Bells];
        let first = play(seed, START, &[]);
        let before = elements.map(|element| instrument(&first, element, START - 1));
        let scene = elements.iter().zip(before).map(|(&element, before)| {
            let others: Vec<_> = InstrumentSet::all_for(element)
                .iter()
                .filter(|&id| id != before)
                .collect();
            allow(element, &others)
        });
        let everyday = Scene::Everyday.controls().instruments;
        let back = elements.map(|element| ControlChange::Instruments {
            element,
            allowed: everyday[element],
        });
        let scene: Vec<_> = scene.collect();
        let cancelled = play(
            seed,
            200,
            &[(START, scene.clone()), (START + 12, back.to_vec())],
        );
        let kept = play(seed, 200, &[(START, scene), (END + 60, back.to_vec())]);
        for (element, before) in elements.into_iter().zip(before) {
            assert_ne!(instrument(&cancelled, element, START + 11), before);
            assert_eq!(
                instrument(&cancelled, element, START + 13),
                before,
                "seed {seed}"
            );
            assert_ne!(
                instrument(&kept, element, 199),
                before,
                "it is not cancelled any more"
            );
        }
        // The pads that had not changed over yet are still those of before.
        let end = SampleTime(200 * SECOND);
        let pads = Transcript::new(&cancelled, end);
        let through = pads
            .of(Element::Pads)
            .filter(|note| note.start < START * SECOND && note.end > (START + 13) * SECOND);
        assert!(through.count() >= 1, "seed {seed}");
    }
}

/// The largest step between two samples of a stretch of the mix.
fn steepest(engine: &mut Engine, seconds: usize, last: &mut f32) -> f32 {
    let mut steepest: f32 = 0.0;
    for _ in 0..seconds * listener::SECOND {
        engine.render();
        for &sample in &engine.mix().left {
            steepest = steepest.max((sample - *last).abs());
            *last = sample;
        }
    }
    steepest
}

#[test]
fn scene_change_and_its_cancelling_are_smooth() {
    for seed in [2, 3] {
        let mut engine = Engine::new(seed, Scene::Everyday.controls());
        let mut last = 0.0;
        steepest(&mut engine, 5, &mut last);
        let usual = steepest(&mut engine, 15, &mut last);
        let before = engine.steering().set().controls.instruments;
        let elements = [
            Element::TunedNoise,
            Element::Drone,
            Element::Pads,
            Element::Bass,
        ];
        let playing = engine.moment().expect("music").instruments;
        let mut scene = vec![level(Element::Noise, 0, 0), ControlChange::Echo(amount(0))];
        scene.extend(elements.map(|element| {
            let others = before[element].iter().filter(|&id| !playing.contains(id));
            let allowed = others.collect();
            ControlChange::Instruments { element, allowed }
        }));
        for &change in &scene {
            engine.apply(Change::Glide(change)).expect("a valid change");
        }
        let during = steepest(&mut engine, 12, &mut last);
        let back = engine
            .steering()
            .before_scene_change()
            .expect("a scene change")
            .controls;
        for element in elements {
            let allowed = back.instruments[element];
            let change = ControlChange::Instruments { element, allowed };
            engine.apply(Change::Glide(change)).expect("a valid change");
        }
        let after = steepest(&mut engine, 12, &mut last);
        println!("seed {seed}: largest step {usual:.4} before, {during:.4} and {after:.4} during");
        assert!(during.max(after) < usual * 1.5);
    }
}

fn glide_to(engine: &mut Engine, controls: &Controls) {
    for change in everything(controls) {
        engine.apply(Change::Glide(change)).expect("a valid change");
    }
}

#[test]
fn every_scene_can_be_visited_and_left() {
    let mut engine = Engine::new(3, Scene::Everyday.controls());
    let mut last = 0.0;
    let mut play = |engine: &mut Engine, seconds| steepest(engine, seconds, &mut last);
    let arrived = |engine: &Engine, controls: &Controls| {
        assert_eq!(engine.steering().current(engine.time()), *controls);
        assert_eq!(engine.steering().before_scene_change(), None);
        let instruments = engine.moment().expect("music").instruments;
        for (element, &allowed) in controls.instruments.iter() {
            let theirs = InstrumentSet::all_for(element).common(instruments);
            // An element that is off keeps the instrument it had last.
            assert!(theirs.is_subset_of(allowed) || !controls.levels[element].is_on());
        }
    };

    play(&mut engine, 10);
    let mut here = play(&mut engine, 15);
    let mut before = Scene::Everyday.controls();
    let others = Scene::ALL
        .into_iter()
        .filter(|&scene| scene != Scene::Everyday);
    for scene in others.chain([Scene::Everyday]) {
        let controls = scene.controls();
        glide_to(&mut engine, &controls);
        let mut during = play(&mut engine, 12);
        let set = engine.steering().before_scene_change();
        assert_eq!(set.expect("a scene change").controls, before);
        if scene == Scene::Pulse {
            // The listener thinks twice. In this scene the percussion enters.
            glide_to(&mut engine, &before);
            during = during.max(play(&mut engine, 26));
            arrived(&engine, &before);
            glide_to(&mut engine, &controls);
            during = during.max(play(&mut engine, 12));
        }
        during = during.max(play(&mut engine, 14));
        arrived(&engine, &controls);
        let there = play(&mut engine, 15);
        println!("{scene:?}: largest step {here:.4} before, {during:.4} between, {there:.4} there");
        assert!(during < here.max(there) * 1.5, "{scene:?}");
        (here, before) = (there, controls);
    }
}

#[test]
fn levels_change_no_notes_in_any_scene() {
    for scene in Scene::ALL {
        let play = |thousandths: Option<u16>| {
            let mut events = Vec::new();
            let mut preview = Engine::new(3, scene.controls()).preview();
            preview.advance(SampleTime(SECOND), &mut events);
            for (element, range) in scene.controls().levels.iter() {
                if let Some(level) = thousandths
                    && range.is_on()
                {
                    let change = self::level(element, level, level);
                    preview.apply(change).expect("a valid change");
                }
            }
            preview.advance(SampleTime(600 * SECOND), &mut events);
            events
        };
        let usual = play(None);
        assert!(
            usual == play(Some(1)) && usual == play(Some(1000)),
            "{scene:?}"
        );
        let plays_percussion = |timed: &TimedEvent| matches!(timed.event, Event::NoteOn(note) if note.element == Element::Percussion);
        assert_eq!(usual.iter().any(plays_percussion), scene == Scene::Pulse);
    }
}
