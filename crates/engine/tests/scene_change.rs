//! What the music does in a scene change, and when one is cancelled.

mod common;

use common::{SECOND, Transcript, amount};
use soundscape_engine::{
    Composition,
    element::Element,
    event::{Event, TimedEvent},
    instruments::InstrumentId,
    scenes::{Change, ControlChange, LevelRange, Scene},
    time::{SampleTime, Tempo},
};

fn level(element: Element, low: u16, high: u16) -> ControlChange {
    let range = LevelRange::new(amount(low), amount(high)).expect("a valid range");
    ControlChange::Level { element, range }
}

/// The seconds at which the listener changes the scene, and at which that is over.
const START: u64 = 30;
const END: u64 = START + 25;

/// The events of the music with changes at these seconds, without its sound.
fn play(seed: u32, seconds: u64, changes: &[(u64, Vec<ControlChange>)]) -> Vec<TimedEvent> {
    let mut preview = Composition::new(seed, Scene::Everyday.controls());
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
    let everyday = Scene::Everyday.controls().instruments;
    for seed in 0..12 {
        let elements = [Element::TunedNoise, Element::Pads, Element::Bells];
        let first = play(seed, START, &[]);
        let before = elements.map(|element| instrument(&first, element, START - 1));
        let scene = elements.iter().zip(before).map(|(&element, before)| {
            // All of them are allowed afterwards too, so that nothing else has to go then.
            ControlChange::Instruments {
                element,
                allowed: everyday[element].without(before),
            }
        });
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

#[test]
fn levels_change_no_notes_in_any_scene() {
    for scene in Scene::ALL {
        let play = |thousandths: Option<u16>| {
            let mut events = Vec::new();
            let mut preview = Composition::new(3, scene.controls());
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
