//! How the composer answers the listener, and how far ahead its plans hold.

mod common;

use std::collections::HashSet;

use common::{Desk, Played, SECOND, amount, everyday, level};
use soundscape_engine::{
    Engine,
    element::Element,
    event::{Event, TimedEvent},
    harmony::{HarmonicPlan, Mode, PitchClass},
    instruments::{InstrumentId, InstrumentSet},
    scenes::{BassStyle, ControlChange, Controls, Scene},
    time::{SampleTime, Tempo},
};

const EVENTS: [Element; 2] = [Element::Bells, Element::Leads];

fn tempo(milli_bpm: u32) -> ControlChange {
    ControlChange::Tempo(Tempo::try_from(milli_bpm).expect("a valid tempo"))
}

/// The notes of one element.
fn notes(desk: &Desk, element: Element) -> Vec<Played> {
    desk.transcript().of(element).copied().collect()
}

#[test]
fn tempo_harmony_and_instrument_come_before_the_first_note() {
    let mut desk = Desk::new(1, everyday());
    desk.play(1);
    let events: Vec<_> = desk.events.iter().map(|timed| timed.event).collect();
    assert!(matches!(
        events[..5],
        [
            Event::Tempo(_),
            Event::Harmony(_),
            Event::Instrument {
                element: Element::Noise,
                ..
            },
            Event::Instrument {
                element: Element::TunedNoise,
                ..
            },
            Event::Instrument {
                element: Element::Drone,
                ..
            },
        ]
    ));
    let is_note = |event: &Event| matches!(event, Event::NoteOn(_));
    let first_note = events.iter().position(is_note).expect("a note");
    let announced = |event: &Event| matches!(event, Event::Instrument { .. });
    assert!(!events[first_note..].iter().any(announced));
}

#[test]
fn notes_come_from_the_seed_and_the_key() {
    let play = |seed, key| {
        let mut controls = everyday();
        controls.key = key;
        Desk::new(seed, controls).play(600).transcript()
    };
    let d = PitchClass::D;
    assert_eq!(play(1, d), play(1, d));
    assert_ne!(play(1, d).notes, play(2, d).notes);
    for key in [d, d.up(6)] {
        let chords = play(1, key).chords();
        assert_eq!(chords[0].1.key, key);
        assert_eq!(chords[0].1.chord.root, key);
    }
}

#[test]
fn notes_start_on_the_first_sample_of_their_beat() {
    let mut desk = Desk::new(1, everyday());
    desk.apply(tempo(97_000)).play(120);
    // Eight beats last 237,525.77 samples.
    let bass = notes(&desk, Element::Bass);
    for bar in 1..20_u64 {
        let expected = (bar * 8 * 60 * SECOND).div_ceil(97);
        assert!(bass.iter().any(|note| note.start == expected), "{bar}");
    }
}

#[test]
fn slower_tempo_glides_and_spreads_the_notes() {
    let mut desk = Desk::new(1, everyday());
    desk.play(1).apply(tempo(30_000)).play(60);
    let tempos: Vec<_> = desk
        .events
        .iter()
        .filter_map(|timed| match timed.event {
            Event::Tempo(tempo) => Some(tempo.milli_bpm()),
            _ => None,
        })
        .collect();
    assert_eq!(tempos[..3], [60_000, 59_990, 59_980]);
    assert_eq!(tempos.last(), Some(&30_000));
    assert_eq!(tempos.len(), 3001);

    let mut steady = Desk::new(1, everyday());
    steady.play(1800);
    let mut slow = desk.clone();
    slow.play(1800);
    let bass = |desk: &Desk| notes(desk, Element::Bass).len();
    let ratio = bass(&steady) as f64 / bass(&slow) as f64;
    assert!((1.8..2.2).contains(&ratio), "{ratio}");
}

#[test]
fn preview_shows_exactly_what_is_played() {
    let mut desk = Desk::new(3, everyday());
    let mut engine = Engine::new(3, desk.controls);
    let blocks = |seconds: usize| seconds * 375;
    let mut opening = Vec::new();
    engine.preview().advance(engine.time(), &mut opening);
    assert_eq!(opening, [], "no block starts before the first");
    for _ in 0..blocks(20) {
        engine.render();
    }
    // The tempo glides during the preview.
    engine.apply(tempo(90_000)).expect("a valid change");
    let mut preview = engine.preview();
    let mut shown = Vec::new();
    let start = engine.time();
    for second in 1..=15 {
        preview.advance(start + second * SECOND, &mut shown);
    }
    let mut played = Vec::new();
    for _ in 0..blocks(15) {
        engine.render();
        played.extend_from_slice(engine.events());
    }
    assert!(played.iter().any(|e| matches!(e.event, Event::Harmony(_))));
    assert_eq!(shown, played);

    // The engine plays what the composer alone writes.
    desk.play(20).apply(tempo(90_000)).play(15);
    let before = desk.events.partition_point(|timed| timed.time < start);
    assert_eq!(desk.events[before..], played);
}

/// The chords that start before a time, with their starts.
fn chords_until(desk: &Desk, end: u64) -> Vec<(u64, PitchClass, Mode, Vec<PitchClass>)> {
    let started = desk.transcript().chords().into_iter();
    started
        .filter(|(start, _)| *start < end)
        .map(|(start, plan)| (start, plan.chord.root, plan.mode, plan.chord.tones.into()))
        .collect()
}

#[test]
fn harmony_is_fixed_for_fifteen_seconds_and_then_follows_the_listener() {
    let changes = [
        ControlChange::Key(PitchClass::D.up(1)),
        ControlChange::Mode(Mode::Lydian),
        tempo(100_000),
    ];
    let mut desk = Desk::new(4, everyday());
    let mut undisturbed = desk.clone();
    undisturbed.play(400);
    let mut early_changes = [0; 3];
    desk.play(100);
    for _ in 0..30 {
        desk.play(7);
        let now = desk.transport.time().0;
        for (change, early_changes) in changes.into_iter().zip(&mut early_changes) {
            let mut other = desk.clone();
            other.apply(change).play(90);
            let chords = |seconds| {
                let until = now + seconds * SECOND;
                [&other, &undisturbed].map(|desk| chords_until(desk, until))
            };
            let [fixed, expected] = chords(15);
            assert_eq!(fixed, expected);
            let [heard, before] = chords(90);
            *early_changes += usize::from(heard != before);
        }
    }
    for (change, early_changes) in changes.into_iter().zip(early_changes) {
        assert!(early_changes > 25, "{change:?} did little: {early_changes}");
    }
}

#[test]
fn chosen_key_and_mode_are_reached_within_two_minutes() {
    let arrival = |changes: &[ControlChange], reached: fn(&HarmonicPlan) -> bool| {
        let mut desk = Desk::new(6, everyday());
        desk.play(200);
        let start = desk.transport.time().0;
        for change in changes {
            desk.apply(*change);
        }
        desk.play(400);
        let chords = desk.transcript().chords();
        let there = chords.iter().position(|(_, plan)| reached(plan));
        let there = there.expect("the harmony gets there");
        assert!(chords[there..].iter().all(|(_, plan)| reached(plan)));
        let settled = chords[there..].windows(2);
        let at_ease = |pair: &[(u64, HarmonicPlan)]| pair[1].0 - pair[0].0 >= 20 * SECOND;
        assert!(
            settled.skip(3).all(at_ease),
            "chords stay as short as on the way"
        );
        (chords[there].0 - start) / SECOND
    };
    let modes = |mode| {
        [
            ControlChange::Mode(mode),
            ControlChange::ModeMayChange(false),
        ]
    };
    let near = arrival(&modes(Mode::Minor), |plan| plan.mode == Mode::Minor);
    assert!((15..=40).contains(&near), "{near} s");
    let far = arrival(&modes(Mode::Lydian), |plan| plan.mode == Mode::Lydian);
    assert!((30..=90).contains(&far), "{far} s");
    let key = [ControlChange::Key(PitchClass::D.up(6))];
    let farthest = arrival(&key, |plan| plan.key == PitchClass::D.up(6));
    assert!((60..=120).contains(&farthest), "{farthest} s");
}

#[test]
fn chosen_key_is_reached_from_any_chord() {
    const LONGEST: u64 = 150;
    let mut times = Vec::new();
    let mut missed = Vec::new();
    for seed in 0..4 {
        let mut controls = everyday();
        controls.key_may_change = seed % 2 == 0;
        // Chords wait for a bar line, which takes longest at the slowest tempo.
        controls.tempo = if seed < 2 { Tempo::MIN } else { controls.tempo };
        let home = (controls.key, controls.mode);
        let mut before = Desk::new(seed, controls);
        before.play(200);
        let keys = (0..12).map(|semitones| PitchClass::D.up(semitones));
        let choices = keys.flat_map(|key| Mode::ALL.map(|mode| (key, mode)));
        for choice in choices.filter(|&choice| choice != home) {
            // Every choice meets the harmony somewhere else.
            before.play(17);
            let start = before.transport.time().0;
            let mut desk = before.clone();
            desk.apply(ControlChange::Key(choice.0))
                .apply(ControlChange::Mode(choice.1));
            // Once there, it only moves on when it has an occasion.
            let arrival = (0..LONGEST / 10).find_map(|_| {
                desk.events.clear();
                desk.play(10);
                desk.events.iter().find_map(|timed| match timed.event {
                    Event::Harmony(plan) if (plan.key, plan.mode) == choice => Some(timed.time.0),
                    _ => None,
                })
            });
            match arrival {
                Some(time) => times.push((time - start) / SECOND),
                None => missed.push((seed, start / SECOND, choice)),
            }
        }
    }
    assert_eq!(missed, [], "not there after {LONGEST} s");
    let late = times.iter().filter(|&&time| time > 120).count();
    assert!(late * 50 < times.len(), "{late} of {}", times.len());
}

#[test]
fn chosen_key_is_reached_even_from_where_the_key_may_be_anyway() {
    let mut controls = everyday();
    controls.key_may_change = true;
    let mut desk = Desk::new(6, controls);
    desk.play(100);
    // E minor is two fifths above D, as far as the key may wander.
    let key = PitchClass::D.up(2);
    desk.apply(ControlChange::Key(key))
        .apply(ControlChange::Mode(Mode::Minor))
        .play(100);
    let plan = *desk.transcript().plan_at(desk.transport.time().0);
    assert_eq!((plan.key, plan.mode), (key, Mode::Minor));
}

#[test]
fn forbidding_a_change_brings_the_harmony_home() {
    let away = |desk: &Desk| {
        let plan = *desk.transcript().plan_at(desk.transport.time().0);
        (plan.key, plan.mode) != (desk.controls.key, desk.controls.mode)
    };
    let mut controls = everyday();
    controls.key_may_change = true;
    let mut desk = Desk::new(2, controls);
    desk.play(60);
    while !away(&desk) {
        desk.play(60);
    }
    desk.apply(ControlChange::KeyMayChange(false))
        .apply(ControlChange::ModeMayChange(false))
        .play(90);
    assert!(!away(&desk));
    desk.events.clear();
    desk.play(1800);
    let moved = desk.events.iter().any(|timed| match timed.event {
        Event::Harmony(plan) => plan.key != PitchClass::D || plan.mode != Mode::Dorian,
        _ => false,
    });
    assert!(!moved);
}

#[test]
fn switching_an_element_leaves_the_others_alone() {
    let play = |element| {
        let mut desk = Desk::new(5, everyday());
        desk.play(60).apply(level(element, 0)).play(600);
        desk.transcript()
    };
    let untouched = Desk::new(5, everyday()).play(660).transcript();
    for off in Element::ALL {
        let music = play(off);
        for element in Element::ALL {
            let same = music.of(element).eq(untouched.of(element));
            // The bass gives its range to the drone, and the leads their turns to the bells.
            let expected = element != off
                && (off, element) != (Element::Bass, Element::Drone)
                && (off, element) != (Element::Leads, Element::Bells)
                || off == Element::Percussion;
            assert_eq!(same, expected, "{element:?} without {off:?}");
        }
        assert_eq!(music.plans, untouched.plans);
        assert!(music.of(off).all(|note| note.end <= 60 * SECOND));
    }
}

#[test]
fn element_without_an_instrument_plays_nothing() {
    for silent in Element::ALL {
        let mut controls = everyday();
        controls.instruments[silent] = InstrumentSet::default();
        let mut desk = Desk::new(5, controls);
        desk.play(300);
        assert_eq!(notes(&desk, silent), []);
        let concerns = |timed: &TimedEvent| matches!(timed.event, Event::Instrument { element, .. } | Event::NoteOff { element, .. } if element == silent);
        assert!(!desk.events.iter().any(concerns));
        if silent == Element::Bass {
            let drone = notes(&desk, Element::Drone);
            assert!(drone.iter().any(|note| note.pitch.0 < 48));
        }
    }
}

#[test]
fn drone_takes_the_low_range_while_the_bass_is_off() {
    let mut desk = Desk::new(1, everyday());
    let lowest_held = |desk: &Desk| {
        let drone = notes(desk, Element::Drone).into_iter();
        let held = drone.filter(|note| note.end == desk.transport.time().0);
        held.map(|note| note.pitch.0).min().expect("a held note")
    };
    desk.play(30);
    assert!(lowest_held(&desk) >= 48);
    desk.apply(level(Element::Bass, 0)).play(1);
    assert!((36..48).contains(&lowest_held(&desk)));
    desk.play(600).apply(level(Element::Bass, 500)).play(1);
    assert!(lowest_held(&desk) >= 48);
}

#[test]
fn switched_on_elements_are_heard_at_once() {
    for element in [Element::Noise, Element::Drone, Element::Pads, Element::Bass] {
        let mut desk = Desk::new(1, everyday());
        // The bass comes back in the middle of a note.
        desk.apply(level(element, 0)).play(81);
        assert_eq!(notes(&desk, element), []);
        let now = desk.transport.time().0;
        desk.apply(level(element, 300)).play(1);
        let first = notes(&desk, element)[0];
        assert_eq!(first.start, now, "{element:?}");
    }
}

#[test]
fn bass_instrument_suits_the_style_where_the_listener_allows_it() {
    use BassStyle::{Long, Plucked};
    use InstrumentId::{Round, Rubber, Sub};
    let mut desk = Desk::new(1, everyday());
    for (allowed, style, expected) in [
        (&[Round, Rubber, Sub][..], Long, Round),
        (&[Round, Rubber, Sub], Plucked, Rubber),
        (&[Rubber, Sub], Long, Sub),
        (&[Sub], Plucked, Sub),
        (&[Rubber], Long, Rubber),
    ] {
        let allowed = allowed.iter().copied().collect();
        let element = Element::Bass;
        desk.apply(ControlChange::Instruments { element, allowed })
            .apply(ControlChange::BassStyle(style))
            .play(20);
        let changes = desk.events.iter().rev();
        let mut announced = changes.filter_map(|timed| match timed.event {
            Event::Instrument {
                element: Element::Bass,
                instrument,
                ..
            } => Some(instrument),
            _ => None,
        });
        assert_eq!(announced.next(), Some(expected), "{style:?}");
    }
}

#[test]
fn bass_style_changes_at_once() {
    let mut desk = Desk::new(1, everyday());
    desk.play(120)
        .apply(ControlChange::BassStyle(BassStyle::Plucked))
        .play(120);
    let lengths = |from: u64, to: u64| {
        let bass = notes(&desk, Element::Bass).into_iter();
        let within = bass.filter(move |note| (from * SECOND..to * SECOND).contains(&note.start));
        within.map(|note| note.end - note.start).collect::<Vec<_>>()
    };
    let mean = |lengths: Vec<u64>| lengths.iter().sum::<u64>() / lengths.len() as u64;
    assert!(mean(lengths(0, 112)) > 3 * SECOND);
    assert!(lengths(120, 240).iter().all(|&length| length <= 2 * SECOND));
}

/// Whoever records the events relies on this: a note without a release would be held forever.
#[test]
fn every_note_is_released_exactly_once() {
    for seed in 0..10 {
        let mut controls = everyday();
        controls.eventfulness = amount(1000);
        let mut desk = Desk::new(seed, controls);
        desk.play(200 + u64::from(seed) * 7)
            .apply(ControlChange::BassStyle(BassStyle::Plucked))
            .apply(tempo(110_000))
            .play(200);
        for element in Element::ALL {
            desk.apply(level(element, 0));
        }
        desk.play(1);
        let mut started = Vec::new();
        let mut released = Vec::new();
        for timed in &desk.events {
            match timed.event {
                Event::NoteOn(note) => started.push((note.id.0, note.element)),
                Event::NoteOff { element, id } => released.push((id.0, element)),
                _ => {}
            }
        }
        for element in EVENTS {
            assert!(started.iter().any(|note| note.1 == element));
        }
        released.sort_by_key(|note| note.0);
        started.sort_by_key(|note| note.0);
        assert_eq!(started, released, "seed {seed}");
    }
}

#[test]
fn eventfulness_adds_figures_and_keeps_the_others() {
    let play = |eventfulness| {
        let mut controls = everyday();
        controls.eventfulness = amount(eventfulness);
        controls.levels[Element::Leads] = everyday().levels[Element::Percussion];
        Desk::new(7, controls).play(1800).transcript()
    };
    let [none, few, many] = [0, 300, 1000].map(play);
    let bells = |music: &common::Transcript| music.of(Element::Bells).copied().collect::<Vec<_>>();
    assert_eq!(bells(&none), []);
    let starts: Vec<_> = bells(&many).iter().map(|note| note.start).collect();
    assert!(bells(&few).iter().all(|note| starts.contains(&note.start)));
    assert!(bells(&few).len() * 2 < bells(&many).len());
    for element in [Element::Bass, Element::Pads, Element::Drone] {
        assert!(none.of(element).eq(many.of(element)));
    }
}

#[test]
fn pulse_decides_how_exactly_events_follow_the_beat() {
    /// A twelfth of a beat, the unit of all note values.
    const TICK: u64 = SECOND / 12;
    let on_the_grid = |pulse| {
        let mut controls = everyday();
        controls.pulse = amount(pulse);
        let music = Desk::new(7, controls).play(1800).transcript();
        let starts = EVENTS.iter().flat_map(|&element| music.of(element));
        let starts: Vec<_> = starts.map(|note| note.start % TICK).collect();
        starts.iter().filter(|&&off| off == 0).count() as f64 / starts.len() as f64
    };
    assert!((on_the_grid(1000) - 1.0).abs() < f64::EPSILON);
    assert!(on_the_grid(300) < 0.1);
}

#[test]
fn events_use_every_kind_of_note_value() {
    let mut controls = everyday();
    controls.pulse = amount(1000);
    controls.eventfulness = amount(1000);
    let music = Desk::new(7, controls).play(3600).transcript();
    // In twelfths of a beat.
    let leads = music.of(Element::Leads);
    let lengths: HashSet<_> = leads
        .map(|note| (note.end - note.start) * 12 / SECOND)
        .collect();
    let [eighth, triplet, quarter, dotted, half, whole] = [6, 8, 12, 18, 24, 48];
    for value in [eighth, triplet, quarter, dotted, half, whole] {
        assert!(lengths.contains(&value), "{value} is not in {lengths:?}");
    }
}

#[test]
fn another_instrument_is_announced_and_takes_over_held_notes() {
    let mut desk = Desk::new(1, everyday());
    desk.play(10);
    let now = desk.transport.time().0;
    // None of them has this one, and none of theirs can turn into it.
    let other = InstrumentId::Rubber;
    for element in Element::ALL {
        assert!(!desk.controls.instruments[element].contains(other));
        desk.controls.instruments[element] = [other].into_iter().collect();
    }
    desk.play(1);
    for element in [Element::Noise, Element::TunedNoise, Element::Drone] {
        assert!(notes(&desk, element).iter().any(|note| note.start == now));
        let announced = TimedEvent {
            time: SampleTime(now),
            event: Event::Instrument {
                element,
                instrument: other,
                gradual: false,
            },
        };
        assert!(desk.events.contains(&announced));
    }
    // Pads hand over one voice at a time.
    let pads = notes(&desk, Element::Pads).into_iter();
    assert_eq!(pads.filter(|note| note.start >= now).count(), 1);
}

/// Everyday, in which every pitched element has a choice of instruments.
fn full_cast() -> Controls {
    Scene::Everyday.controls()
}

/// Whether an instrument suits the long notes of Everyday, which a bass that only fades does not.
fn suits_long_notes(id: InstrumentId) -> bool {
    let definition = id.definition();
    definition.element != Element::Bass || definition.profile.sustain > 0.0
}

/// Every change of instrument after the first ones, with its time in seconds.
fn instrument_changes(desk: &Desk) -> Vec<(u64, Element, InstrumentId, bool)> {
    let changes = desk.events.iter().filter_map(|timed| match timed.event {
        Event::Instrument {
            element,
            instrument,
            gradual,
        } if timed.time.0 > 0 => Some((timed.time.0 / SECOND, element, instrument, gradual)),
        _ => None,
    });
    changes.collect()
}

#[test]
fn seeds_start_with_different_instruments() {
    let first = |seed| {
        let mut desk = Desk::new(seed, full_cast());
        desk.apply(level(Element::Percussion, 300)).play(1);
        let first = desk.events.iter().filter_map(|timed| match timed.event {
            Event::Instrument {
                element,
                instrument,
                gradual: false,
            } => Some((element, instrument)),
            _ => None,
        });
        first.collect::<Vec<_>>()
    };
    let mut heard = HashSet::new();
    for seed in 0..40 {
        heard.extend(first(seed));
        assert_eq!(first(seed), first(seed));
    }
    for element in Element::ALL {
        for instrument in full_cast().instruments[element].iter() {
            let is_heard = heard.contains(&(element, instrument));
            assert_eq!(is_heard, suits_long_notes(instrument), "{instrument:?}");
        }
    }
}

#[test]
fn rare_instrument_plays_if_the_listener_allows_no_other() {
    for (element, instrument) in [
        (Element::Pads, InstrumentId::SoftStrings),
        (Element::Bells, InstrumentId::SingingBowl),
    ] {
        let mut controls = full_cast();
        controls.instruments[element] = [instrument].into_iter().collect();
        for seed in 0..5 {
            let mut desk = Desk::new(seed, controls);
            desk.play(1);
            let played = desk.events.iter().any(|timed| {
                matches!(timed.event, Event::Instrument { element: of, instrument: id, .. }
                    if of == element && id == instrument)
            });
            assert!(played, "{instrument:?} with seed {seed}");
        }
    }
}

#[test]
fn elements_change_their_instrument_one_at_a_time() {
    let mut per_hour = 0.0;
    let mut elements = HashSet::new();
    for seed in 0..2 {
        let mut desk = Desk::new(seed, full_cast());
        desk.play(4 * 3600);
        let changes = instrument_changes(&desk);
        per_hour += changes.len() as f64 / 8.0;
        assert!(changes[0].0 >= 240);
        for pair in changes.windows(2) {
            assert!(pair[1].0 - pair[0].0 >= 240, "{pair:?}");
            assert_ne!(pair[1].1, pair[0].1, "another element's turn");
        }
        let waits = changes.windows(2).map(|pair| pair[1].0 - pair[0].0);
        assert!(waits.collect::<HashSet<_>>().len() > changes.len() / 2);
        for (_, element, instrument, _) in changes {
            assert!(
                desk.controls.instruments[element]
                    .iter()
                    .any(|id| id == instrument)
            );
            assert!(suits_long_notes(instrument), "{instrument:?}");
            elements.insert(element);
        }
    }
    println!("{per_hour:.1} changes of instrument per hour");
    assert!((4.5..7.5).contains(&per_hour), "{per_hour}");
    assert_eq!(elements.len(), 6, "every element with a choice");
}

#[test]
fn alike_instruments_turn_into_each_other_without_another_note() {
    let mut controls = full_cast();
    for element in Element::ALL {
        if element != Element::Drone {
            controls.instruments[element] = controls.instruments[element].iter().take(1).collect();
        }
    }
    let mut desk = Desk::new(1, controls);
    desk.play(3600);
    let changes = instrument_changes(&desk);
    assert!(changes.len() >= 4);
    let music = desk.transcript();
    let chords = music.chords();
    for (time, element, _, gradual) in changes {
        assert!(element == Element::Drone && gradual);
        let started = |note: &&Played| note.start / SECOND == time;
        let struck = music.of(element).any(|note| started(&note));
        let chord = chords.iter().any(|(start, _)| start / SECOND == time);
        assert!(!struck || chord);
    }
}

#[test]
fn pads_hand_over_one_voice_at_a_time() {
    let mut controls = full_cast();
    let element = Element::Pads;
    controls.instruments[element] = [InstrumentId::WarmAnalogue].into_iter().collect();
    let mut desk = Desk::new(1, controls);
    desk.play(100);
    let now = desk.transport.time().0;
    let allowed = [InstrumentId::BowedMetal].into_iter().collect();
    desk.apply(ControlChange::Instruments { element, allowed })
        .play(100);
    let voices = notes(&desk, element);
    let held: Vec<_> = voices
        .iter()
        .filter(|n| n.start < now && n.end >= now)
        .collect();
    assert_eq!(held.len(), 4);
    let mut ends: Vec<_> = held.iter().map(|note| note.end).collect();
    ends.sort_unstable();
    assert!(
        ends[3] <= now + 60 * SECOND + 128,
        "all have moved after a minute"
    );
    // Voices that move with a chord may come close to one that is due.
    let together = ends.windows(2).filter(|pair| pair[1] == pair[0]);
    assert_eq!(together.count(), 0);
}

/// The mixer keeps one outgoing instrument and fades out any before it.
#[test]
fn pads_wait_on_the_previous_instrument_only() {
    let element = Element::Pads;
    let mut desk = Desk::new(1, full_cast());
    let mut changes = Vec::new();
    for id in [InstrumentId::Round, InstrumentId::Sub, InstrumentId::Rubber] {
        desk.controls.instruments[element] = [id].into_iter().collect();
        changes.push(desk.transport.time().0);
        desk.play(6);
    }
    let voices = notes(&desk, element);
    let (second, third) = (changes[1], changes[2]);
    let since_the_first = voices.iter().filter(|note| note.start < second);
    let still_held = since_the_first.clone().filter(|note| note.end > second);
    assert_eq!(still_held.count(), 3, "they wait for their turn");
    assert!(since_the_first.clone().all(|note| note.end <= third));
}

#[test]
fn listener_who_switches_elements_holds_back_other_changes() {
    let mut desk = Desk::new(2, full_cast());
    // Otherwise there would be several changes in this time.
    for round in 0..12 {
        let level = level(Element::Bells, if round % 2 == 0 { 0 } else { 300 });
        desk.play(200).apply(level);
    }
    assert_eq!(instrument_changes(&desk), []);
    desk.play(300);
    assert_eq!(instrument_changes(&desk).len(), 1);
}

#[test]
fn composing_allocates_nothing() {
    let mut controls = full_cast();
    controls.temperature = amount(1000);
    let mut desk = Desk::new(1, controls);
    desk.play(1);
    desk.events.reserve(10_000);
    let allocations = allocation_counter::measure(|| {
        desk.play(600).apply(tempo(90_000)).play(10);
    });
    assert_eq!(allocations.count_total, 0);
    assert_ne!(instrument_changes(&desk), []);
}

#[test]
fn stored_composer_continues_exactly() {
    let mut controls = full_cast();
    controls.temperature = amount(1000);
    let mut desk = Desk::new(8, controls);
    for moment in 0..12 {
        desk.play(60 + moment);
        if moment == 6 {
            desk.apply(tempo(45_000))
                .apply(ControlChange::Key(PitchClass::C));
            desk.play(2);
        }
        let stored = postcard::to_allocvec(&desk.composer).expect("a composer can be stored");
        assert!(stored.len() < 2000, "{} bytes", stored.len());
        let mut original = desk.clone();
        let mut restored = desk.clone();
        restored.composer = postcard::from_bytes(&stored).expect("a readable composer");
        original.play(120);
        restored.play(120);
        assert!(original.events == restored.events, "moment {moment}");
    }
    assert!(instrument_changes(&desk).len() > 2);
}
