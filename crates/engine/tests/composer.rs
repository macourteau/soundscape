//! How the composer answers the listener, and how far ahead its plans hold.

mod common;

use common::{Desk, Played, SECOND, amount, everyday, level};
use soundscape_engine::{
    Engine,
    element::Element,
    event::{Event, TimedEvent},
    harmony::{HarmonicPlan, Mode, PitchClass},
    instruments::{InstrumentId, InstrumentSet},
    scenes::{BassStyle, ControlChange},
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
            Event::NoteOn(_),
            Event::Instrument {
                element: Element::TunedNoise,
                ..
            },
        ]
    ));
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
    steady.play(3600);
    let mut slow = desk.clone();
    slow.play(3600);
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
fn chords_until(desk: &Desk, end: SampleTime) -> Vec<(u64, PitchClass, Mode, Vec<PitchClass>)> {
    let started = desk.transcript().chords().into_iter();
    started
        .filter(|(start, _)| *start < end.0)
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
    for change in changes {
        let mut early_changes = 0;
        for moment in 0..30 {
            let mut desk = Desk::new(4, everyday());
            desk.play(100 + 7 * moment);
            let mut other = desk.clone();
            other.apply(change);
            let fixed = desk.transport.time() + 15 * SECOND;
            desk.play(120);
            other.play(120);
            let common = chords_until(&desk, fixed);
            assert_eq!(chords_until(&other, fixed), common);
            let all = |desk: &Desk| chords_until(desk, desk.transport.time());
            early_changes += usize::from(all(&other) != all(&desk));
        }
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
    desk.play(3600);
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
        desk.play(600);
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
    for seed in 0..20 {
        let mut controls = everyday();
        controls.eventfulness = amount(1000);
        let mut desk = Desk::new(seed, controls);
        desk.play(300 + u64::from(seed) * 7)
            .apply(ControlChange::BassStyle(BassStyle::Plucked))
            .apply(tempo(110_000))
            .play(300);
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
        Desk::new(7, controls).play(3600).transcript()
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
        let music = Desk::new(7, controls).play(3600).transcript();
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
    let lengths: std::collections::HashSet<_> = leads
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
    // Any other instrument will do. While the engine has one only, there is nothing to change to.
    let Some(other) = InstrumentId::ALL.into_iter().nth(1) else {
        return;
    };
    for element in Element::ALL {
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
            },
        };
        assert!(desk.events.contains(&announced));
    }
    // Pads hand over one voice at a time.
    assert!(
        notes(&desk, Element::Pads)
            .iter()
            .all(|note| note.start < now)
    );
}

#[test]
fn composing_allocates_nothing() {
    let mut desk = Desk::new(1, everyday());
    desk.play(1);
    desk.events.reserve(10_000);
    let allocations = allocation_counter::measure(|| {
        desk.play(600).apply(tempo(90_000)).play(10);
    });
    assert_eq!(allocations.count_total, 0);
}

#[test]
fn stored_composer_continues_exactly() {
    let mut desk = Desk::new(8, everyday());
    for moment in 0..12 {
        desk.play(20 + moment);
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
}
