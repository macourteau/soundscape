//! When the percussion plays, and what.
//!
//! Run with `--nocapture` to see the figures.

mod common;

use std::collections::HashSet;

use common::{Desk, Played, SECOND, amount, level};
use soundscape_engine::{
    Engine,
    element::Element,
    event::{Event, TimedEvent},
    scenes::{Controls, Scene},
    time::Tempo,
};

const MINUTE: u64 = 60 * SECOND;

/// The keys of the drums in General MIDI: bass drum, side stick and cabasa.
const THUD: u8 = 36;
const TAP: u8 = 37;
const BRUSH: u8 = 69;

fn play(seed: u32, controls: Controls, minutes: u64) -> Desk {
    let mut desk = Desk::new(seed, controls);
    desk.play(minutes * 60);
    desk
}

fn strokes(desk: &Desk) -> Vec<Played> {
    let played = desk.transcript();
    played.of(Element::Percussion).copied().collect()
}

/// The length of a pattern in samples.
fn pattern(controls: &Controls) -> u64 {
    (8.0 * controls.tempo.samples_per_beat()) as u64
}

/// The times of the first and the last stroke of every stretch.
fn stretches(strokes: &[Played]) -> Vec<(u64, u64)> {
    let stretches = strokes.chunk_by(|a, b| b.start - a.start < MINUTE);
    stretches
        .map(|stretch| (stretch[0].start, stretch[stretch.len() - 1].start))
        .collect()
}

fn pulse_at(tempo: Tempo, temperature: u16) -> Controls {
    let mut controls = Scene::Pulse.controls();
    controls.tempo = tempo;
    controls.temperature = amount(temperature);
    controls
}

#[test]
fn stretches_last_six_to_twelve_minutes_and_rests_are_no_shorter() {
    let mut share = Vec::new();
    for (seed, tempo) in [(1, Tempo::MIN), (2, Tempo::from_bpm(76)), (3, Tempo::MAX)] {
        let mut timetables = Vec::new();
        for temperature in [0, 1000] {
            let desk = play(seed, pulse_at(tempo, temperature), 4 * 60);
            let strokes = strokes(&desk);
            let stretches = stretches(&strokes);
            assert!(stretches.len() >= 8);
            // The last one may still be going on.
            let whole = &stretches[..stretches.len() - 1];
            for (first, last) in whole {
                let length = last - first;
                assert!((6 * MINUTE..=12 * MINUTE).contains(&length), "{length}");
                share.push(length as f64 / (12 * MINUTE) as f64);
            }
            for pair in stretches.windows(2) {
                let rest = pair[1].0 - pair[0].1;
                assert!((12 * MINUTE..16 * MINUTE).contains(&rest), "{rest}");
            }
            timetables.push(strokes);
        }
        assert!(timetables[0] == timetables[1], "the temperature has no say");
    }
    share.sort_by(f64::total_cmp);
    assert!(share[share.len() - 1] - share[0] > 0.3, "all are as long");
}

#[test]
fn nothing_else_enters_leaves_or_changes_near_the_ends_of_a_stretch() {
    let mut others = 0;
    for seed in 0..5 {
        let controls = pulse_at(Tempo::from_bpm(76), 1000);
        let desk = play(seed, controls, 4 * 60);
        let changes = desk.events.iter().filter_map(|timed| match timed.event {
            Event::Instrument { .. } if timed.time.0 > 0 => Some(timed.time.0),
            _ => None,
        });
        let changes: Vec<_> = changes.collect();
        let ends: Vec<_> = stretches(&strokes(&desk))
            .into_iter()
            .flat_map(|(first, last)| [first, last])
            // One that is going on has no end yet.
            .filter(|end| desk.transport.time().0 - end > MINUTE)
            .collect();
        let calm = 4 * MINUTE - 2 * pattern(&controls);
        for (index, &change) in changes.iter().enumerate() {
            let changes = changes[..index].iter();
            for &other in changes.chain(&ends) {
                assert!(
                    change.abs_diff(other) >= calm,
                    "seed {seed}: {change} {other}"
                );
            }
        }
        others += changes.len();
    }
    println!("{:.1} changes of instrument per hour", others as f64 / 20.0);
    assert!(others >= 40, "{others}: the percussion leaves no room");
}

#[test]
fn every_pattern_of_a_stretch_has_a_stroke_on_the_grid() {
    let controls = Scene::Pulse.controls();
    let desk = play(5, controls, 3 * 60);
    let strokes = strokes(&desk);
    let mut keys = HashSet::new();
    for pair in strokes.windows(2) {
        let gap = pair[1].start - pair[0].start;
        assert!(gap < 2 * pattern(&controls) || gap > 12 * MINUTE, "{gap}");
        // Never within the range in which regular changes tremble.
        assert!(gap >= SECOND * 3 / 10, "{gap}");
    }
    let bass = desk.transcript();
    let bass: HashSet<_> = bass.of(Element::Bass).map(|note| note.start).collect();
    let half_beat = controls.tempo.samples_per_beat() / 2.0;
    for stroke in &strokes {
        let from_grid = (stroke.start as f64 / half_beat).fract() * half_beat;
        assert!(from_grid < 1.0 || half_beat - from_grid < 1.0);
        keys.insert(stroke.pitch.0);
    }
    assert_eq!(keys, HashSet::from([THUD, TAP, BRUSH]));
    let first_beat = |stroke: &&Played| stroke.start % pattern(&controls) < 2;
    assert_eq!(strokes.iter().filter(first_beat).count(), 0);
    assert!(!bass.is_empty());
}

#[test]
fn pulse_adds_strokes_and_a_free_one_is_only_brushed() {
    let counts = [0, 300, 850, 1000].map(|pulse| {
        let mut controls = Scene::Pulse.controls();
        controls.pulse = amount(pulse);
        let strokes = strokes(&play(3, controls, 2 * 60));
        if pulse == 0 {
            assert!(strokes.iter().all(|stroke| stroke.pitch.0 == BRUSH));
        }
        strokes.len()
    });
    println!("strokes in 2 hours: {counts:?}");
    assert!(counts.is_sorted_by(|a, b| a < b), "{counts:?}");
}

#[test]
fn only_the_listener_and_the_pulse_decide_what_the_percussion_plays() {
    let usual = strokes(&play(4, Scene::Pulse.controls(), 90));
    let mut controls = Scene::Pulse.controls();
    controls.eventfulness = amount(1000);
    controls.temperature = amount(0);
    for element in [Element::Bass, Element::Drone, Element::Bells] {
        controls.levels[element] = Scene::Everyday.controls().levels[Element::Percussion];
    }
    let others = strokes(&play(4, controls, 90));
    assert!(others == usual, "another control has a say");
}

#[test]
fn percussion_starts_soon_after_it_is_switched_on_and_stops_at_once() {
    let mut desk = Desk::new(6, Scene::Everyday.controls());
    desk.play(125);
    assert_eq!(strokes(&desk), []);
    let on = desk.transport.time().0;
    desk.apply(level(Element::Percussion, 400)).play(100);
    let off = desk.transport.time().0;
    desk.apply(level(Element::Percussion, 0)).play(20 * 60);
    let first = strokes(&desk);
    assert!(first[0].start - on <= 8 * SECOND, "within one pattern");
    let half_beat = SECOND / 2;
    assert!(first.iter().all(|stroke| stroke.start % half_beat == 0));
    assert!(first.iter().all(|stroke| stroke.end <= off));
    // It does not pick up the stretch that was cut short.
    let on = desk.transport.time().0;
    desk.apply(level(Element::Percussion, 400)).play(14 * 60);
    let second = stretches(&strokes(&desk)[first.len()..])[0];
    assert!(second.0 - on <= 8 * SECOND && second.1 - on >= 6 * MINUTE);
}

#[test]
fn percussion_switched_on_between_two_beats_still_starts_on_the_beat() {
    let on = Scene::Pulse.controls();
    let mut controls = on;
    controls.levels[Element::Percussion] = Scene::Everyday.controls().levels[Element::Percussion];
    let half_beat = on.tempo.samples_per_beat() / 2.0;
    for seconds in 20..32 {
        let mut desk = Desk::new(3, controls);
        desk.play(seconds);
        desk.apply(level(Element::Percussion, 600)).play(20);
        let strokes = strokes(&desk);
        assert_ne!(strokes, []);
        for stroke in strokes {
            let beats = stroke.start as f64 / half_beat;
            let from_grid = (beats - beats.round()).abs() * half_beat;
            assert!(from_grid <= 1.0, "on at {seconds} s: {stroke:?}");
        }
    }
}

#[test]
fn stretch_begins_and_ends_sparsely() {
    let controls = Scene::Pulse.controls();
    let pattern = pattern(&controls);
    for seed in 0..10 {
        let strokes = strokes(&play(seed, controls, 13));
        let (first, last) = stretches(&strokes)[0];
        let within = |from: u64, to: u64| {
            let during = strokes.iter().filter(|s| (from..to).contains(&s.start));
            during.count()
        };
        let middle = within(first + 5 * pattern, first + 8 * pattern);
        assert!(within(0, 3 * pattern) <= 3 && middle >= 6, "seed {seed}");
        assert!(within(last - 2 * pattern, last + 1) <= 3, "seed {seed}");
    }
}

#[test]
fn busy_listener_cannot_stretch_a_stretch() {
    let mut desk = Desk::new(2, Scene::Pulse.controls());
    for round in 0..14 {
        let bells = level(Element::Bells, if round % 2 == 0 { 0 } else { 300 });
        desk.play(100).apply(bells);
    }
    let (first, last) = stretches(&strokes(&desk))[0];
    assert!((11 * MINUTE..=12 * MINUTE).contains(&(last - first)));
}

/// Renders until a time and adds the events.
fn render(engine: &mut Engine, end: u64, events: &mut Vec<TimedEvent>) {
    while engine.time().0 < end {
        engine.render();
        events.extend_from_slice(engine.events());
    }
}

/// The same, while a copy that is restored again and again does so too.
fn compare(engine: &mut Engine, end: u64, events: &mut Vec<TimedEvent>) {
    while engine.time().0 < end {
        let mut copy = Engine::restore(&engine.snapshot()).expect("a readable snapshot");
        for _ in 0..701 {
            assert!(engine.render() == copy.render(), "at {:?}", engine.time());
            assert_eq!(engine.events(), copy.events());
            events.extend_from_slice(engine.events());
        }
    }
}

#[test]
fn restored_engine_and_preview_agree_on_when_a_stretch_ends_and_the_next_one_begins() {
    // Without the other elements this is quicker to render.
    let mut controls = Scene::Pulse.controls();
    for element in Element::ALL {
        if element != Element::Percussion {
            controls.levels[element] = Scene::Everyday.controls().levels[Element::Percussion];
        }
    }
    let ends = |seed: u32| {
        let stretches = stretches(&strokes(&play(seed, controls, 40)));
        (stretches[0].1, stretches[1].0)
    };
    let seed = (0..20).min_by_key(|&seed| ends(seed).1);
    let seed = seed.expect("several seeds");
    let (end, beginning) = ends(seed);

    let mut engine = Engine::new(seed, controls);
    let mut preview = engine.preview();
    let mut played = Vec::new();
    render(&mut engine, end - 20 * SECOND, &mut played);
    compare(&mut engine, end + 10 * SECOND, &mut played);
    render(&mut engine, beginning - 10 * SECOND, &mut played);
    compare(&mut engine, beginning + 20 * SECOND, &mut played);
    assert!(engine.output().peak() > 0.0);

    let mut shown = Vec::new();
    preview.advance(engine.time(), &mut shown);
    assert!(shown == played, "the preview shows something else");
}
