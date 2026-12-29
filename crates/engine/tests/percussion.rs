//! When the percussion plays, and what.
//!
//! Run with `--nocapture` to see the figures.

mod common;

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use common::{Desk, Played, SECOND, amount, level};
use soundscape_engine::{
    Composition,
    composer::Composer,
    element::Element,
    event::Event,
    scenes::{BassStyle, ControlChange, Controls, Scene},
    time::Tempo,
};

const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;

/// The keys of the drums and cymbals: in General MIDI bass drum, side stick, closed and pedal
/// hi-hat, crash and cabasa. It has none for the reverse crash.
const THUD: u8 = 36;
const TAP: u8 = 37;
const HAT: u8 = 42;
const ECHOING_HAT: u8 = 44;
const CRASH: u8 = 49;
const BRUSH: u8 = 69;
const REVERSE_CRASH: u8 = 88;

fn play(seed: u32, controls: Controls, minutes: u64) -> Desk {
    let mut desk = Desk::new(seed, controls);
    desk.play(minutes * 60);
    desk
}

/// Two hours of the Pulse scene for each seed, from 0 on.
static PULSE: LazyLock<Vec<Desk>> = LazyLock::new(|| {
    let play = |seed| play(seed, Scene::Pulse.controls(), 2 * 60);
    (0..8).map(play).collect()
});

/// Four hours of the same at the highest temperature.
static HOT: LazyLock<Vec<Desk>> = LazyLock::new(|| {
    let mut controls = Scene::Pulse.controls();
    controls.temperature = amount(1000);
    (0..3).map(|seed| play(seed, controls, 4 * 60)).collect()
});

/// The strokes of the drums, which follow the pattern.
fn strokes(desk: &Desk) -> Vec<Played> {
    percussion(desk).1
}

/// The cymbals, which are rare, and the drums.
fn percussion(desk: &Desk) -> (Vec<Played>, Vec<Played>) {
    let played = desk.transcript();
    let played = played.of(Element::Percussion).copied();
    played.partition(|stroke| [CRASH, REVERSE_CRASH].contains(&stroke.pitch.0))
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

#[test]
fn stretches_last_six_to_twelve_minutes_and_rests_are_no_shorter() {
    let extremes = [(1, Tempo::MIN), (3, Tempo::MAX)].map(|(seed, tempo)| {
        let mut controls = Scene::Pulse.controls();
        controls.tempo = tempo;
        play(seed, controls, 2 * 60)
    });
    let mut share = Vec::new();
    for desk in extremes.iter().chain(PULSE.iter()).chain(HOT.iter()) {
        let stretches = stretches(&strokes(desk));
        assert!(stretches.len() as u64 >= 2 * desk.transport.time().0 / HOUR);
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
    }
    share.sort_by(f64::total_cmp);
    assert!(share[share.len() - 1] - share[0] > 0.3, "all are as long");
}

#[test]
fn nothing_else_enters_leaves_or_changes_near_the_ends_of_a_stretch() {
    let mut others = 0;
    for desk in HOT.iter() {
        let changes = desk.events.iter().filter_map(|timed| match timed.event {
            // A stretch may begin with another kit.
            Event::Instrument { element, .. } if element != Element::Percussion => {
                Some(timed.time.0).filter(|&time| time > 0)
            }
            _ => None,
        });
        let changes: Vec<_> = changes.collect();
        let ends: Vec<_> = stretches(&strokes(desk))
            .into_iter()
            .flat_map(|(first, last)| [first, last])
            // One that is going on has no end yet.
            .filter(|end| desk.transport.time().0 - end > MINUTE)
            .collect();
        let calm = 4 * MINUTE - 2 * pattern(&desk.controls);
        for (index, &change) in changes.iter().enumerate() {
            let changes = changes[..index].iter();
            for &other in changes.chain(&ends) {
                assert!(change.abs_diff(other) >= calm, "{change} {other}");
            }
        }
        others += changes.len();
    }
    println!("{:.1} changes of instrument per hour", others as f64 / 12.0);
    assert!(others >= 24, "{others}: the percussion leaves no room");
}

#[test]
fn every_pattern_of_a_stretch_has_a_stroke_on_the_grid() {
    let mut keys = HashSet::new();
    for desk in PULSE.iter() {
        let strokes = strokes(desk);
        let bass = desk.transcript();
        let bass: HashSet<_> = bass.of(Element::Bass).map(|note| note.start).collect();
        for pair in strokes.windows(2) {
            let gap = pair[1].start - pair[0].start;
            let is_rest = gap > 12 * MINUTE;
            assert!(gap < 2 * pattern(&desk.controls) || is_rest, "{gap}");
            // Never within the range in which regular changes tremble.
            assert!(gap >= SECOND * 3 / 10, "{gap}");
        }
        let half_beat = desk.controls.tempo.samples_per_beat() / 2.0;
        for stroke in &strokes {
            let from_grid = (stroke.start as f64 / half_beat).fract() * half_beat;
            let is_even = from_grid < 1.0 || half_beat - from_grid < 1.0;
            assert!(is_even || bass.contains(&stroke.start));
            keys.insert(stroke.pitch.0);
        }
    }
    assert_eq!(keys, HashSet::from([THUD, TAP, HAT, ECHOING_HAT, BRUSH]));
}

/// The start in beats of every stroke or note, by the bar it is in.
fn by_bar(notes: &[Played], controls: &Controls) -> HashMap<u64, Vec<(u8, f64)>> {
    let mut bars: HashMap<_, Vec<_>> = HashMap::new();
    for note in notes {
        let beats = note.start as f64 / controls.tempo.samples_per_beat();
        // Notes start on the first sample after their beat.
        let beats = (beats * 1000.0).floor() / 1000.0;
        let bar = bars.entry((beats / 4.0) as u64).or_default();
        bar.push((note.pitch.0, beats % 4.0));
    }
    bars
}

#[test]
fn low_drum_marks_the_bars_and_goes_with_the_bass() {
    let controls = Scene::Pulse.controls();
    let is_near = |a: f64, b: f64| (a - b).abs() < 0.01;
    let (mut all, mut marked, mut low, mut together, mut uneven) = (0, 0, 0, 0, 0);
    for (seed, desk) in PULSE.iter().enumerate() {
        let strokes = strokes(desk);
        let bar = 4.0 * controls.tempo.samples_per_beat();
        for (first, last) in stretches(&strokes) {
            all += ((last - first) as f64 / bar) as usize;
        }
        let strokes = by_bar(&strokes, &controls);
        let bass: Vec<_> = desk.transcript().of(Element::Bass).copied().collect();
        let bass = by_bar(&bass, &controls);
        let (mut uneven_patterns, mut echoing) = (HashSet::new(), HashSet::new());
        for (bar, strokes) in strokes {
            let notes = bass.get(&bar).map_or(&[][..], Vec::as_slice);
            let has_note = |beat| notes.iter().any(|&(_, note)| is_near(note, beat));
            let is_low = |&(key, beat): &(u8, f64)| (key == THUD).then_some(beat);
            marked += usize::from(strokes.iter().filter_map(is_low).any(|beat| beat < 0.01));
            for beat in strokes.iter().filter_map(is_low) {
                low += 1;
                together += usize::from(has_note(beat));
                assert!(has_note(beat) || is_near(beat % 2.0, 0.0), "{seed}: {beat}");
            }
            if notes
                .iter()
                .any(|&(_, note)| !is_near(note * 2.0, (note * 2.0).round()))
            {
                uneven += 1;
                uneven_patterns.insert(bar / 2);
                assert!(
                    strokes
                        .iter()
                        .all(|&(_, beat)| beat < 0.01 || has_note(beat))
                );
            }
            if strokes.iter().any(|&(key, _)| key == ECHOING_HAT) {
                echoing.insert(bar / 2);
            }
        }
        // The repeats of an echo would play against uneven notes.
        assert!(uneven_patterns.is_disjoint(&echoing), "{seed}");
    }
    let share = |part: usize, whole: usize| part as f64 / whole as f64;
    println!(
        "{:.2} of {all} bars begin with the low drum",
        share(marked, all)
    );
    println!(
        "{:.2} of its strokes are with the bass, {uneven} bars are uneven",
        share(together, low)
    );
    assert!(share(marked, all) > 0.75);
    assert!(share(together, low) > 0.75);
    assert!(uneven > 20);
}

#[test]
fn drums_go_along_when_the_bass_changes_its_style() {
    let (mut low, mut joining) = (0, 0);
    for seed in 0..100 {
        // The change comes at another place in the pattern at each tempo.
        let mut controls = Scene::Pulse.controls();
        controls.tempo = Tempo::from_bpm(60 + seed % 40);
        let pattern = pattern(&controls);
        let half_beat = controls.tempo.samples_per_beat() / 2.0;
        let half_bar = 4.0 * half_beat;
        let mut undisturbed = Desk::new(seed, controls);
        for second in 1..76 {
            undisturbed.play(1);
            // At first a stretch has one stroke in every pattern.
            if (12..60).contains(&second) {
                continue;
            }
            let mut desk = undisturbed.clone();
            let before = strokes(&desk);
            let changed = desk.transport.time().0;
            // Now and then the listener thinks twice.
            for style in [BassStyle::Long, BassStyle::Plucked, BassStyle::Long] {
                desk.apply(ControlChange::BassStyle(style))
                    .play(u64::from(seed % 2));
            }
            desk.play(7);
            let strokes = strokes(&desk);
            let place = format!("seed {seed}, {second} s: {strokes:?}");

            let transcript = desk.transcript();
            let has_note = |time| transcript.of(Element::Bass).any(|note| note.start == time);
            for stroke in &strokes[before.len()..] {
                assert!(stroke.start >= changed, "{place}");
                if stroke.pitch.0 == THUD {
                    low += 1;
                    let off = stroke.start as f64 % half_bar;
                    if off.min(half_bar - off) > 1.0 {
                        assert!(has_note(stroke.start), "{place}");
                        joining += 1;
                    }
                }
            }
            // What has been played stays, and nothing follows on its heels.
            let same = |(a, b): (&Played, &Played)| (a.pitch, a.start) == (b.pitch, b.start);
            assert!(before.iter().zip(&strokes).all(same), "{place}");
            for pair in strokes.windows(2) {
                let gap = pair[1].start - pair[0].start;
                assert!(gap as f64 >= half_beat - 1.0, "{place}");
                let is_thin = pair[1].start < 24 * SECOND;
                assert!(
                    !is_thin || pair[0].start / pattern < pair[1].start / pattern,
                    "{place}"
                );
            }
        }
    }
    println!("{low} low strokes after a change, {joining} with the bass between the beats");
    assert!(joining > 100);
}

#[test]
fn pulse_adds_strokes_and_a_free_one_is_only_brushed() {
    let counts = [0, 300, 850, 1000].map(|pulse| {
        let mut controls = Scene::Pulse.controls();
        controls.pulse = amount(pulse);
        let strokes = strokes(&play(3, controls, 60));
        if pulse == 0 {
            assert!(strokes.iter().all(|stroke| stroke.pitch.0 == BRUSH));
        }
        strokes.len()
    });
    println!("strokes in an hour: {counts:?}");
    assert!(counts.is_sorted_by(|a, b| a < b), "{counts:?}");
}

#[test]
fn only_the_listener_and_the_pulse_decide_what_the_percussion_plays() {
    let mut controls = Scene::Pulse.controls();
    controls.eventfulness = amount(1000);
    controls.temperature = amount(0);
    for element in [Element::Bass, Element::Drone, Element::Bells] {
        controls.levels[element] = Scene::Everyday.controls().levels[Element::Percussion];
    }
    let cold = [play(4, controls, 60)];
    for (others, usual) in cold
        .iter()
        .zip(&PULSE[4..])
        .chain(HOT.iter().zip(&PULSE[..]))
    {
        let end = others.transport.time().min(usual.transport.time()).0;
        let within = |desk| {
            let mut strokes = strokes(desk);
            strokes.retain(|stroke| stroke.end < end);
            strokes
        };
        assert!(within(others) == within(usual), "another control has a say");
    }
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
    let pattern = pattern(&Scene::Pulse.controls());
    let mut middles = 0;
    for (seed, desk) in PULSE.iter().enumerate() {
        let strokes = strokes(desk);
        let (first, last) = stretches(&strokes)[0];
        let within = |from: u64, to: u64| {
            let during = strokes.iter().filter(|s| (from..to).contains(&s.start));
            during.count()
        };
        let middle = within(first + 5 * pattern, first + 8 * pattern);
        assert!(within(0, 3 * pattern) <= 3 && middle >= 3, "seed {seed}");
        middles += middle;
        assert!(within(last - 2 * pattern, last + 1) <= 3, "seed {seed}");
    }
    assert!(middles >= 64, "{middles}");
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

#[test]
fn some_hats_echo_and_leave_room_for_it() {
    let controls = Scene::Pulse.controls();
    let mut patterns = [Vec::new(), Vec::new(), Vec::new()];
    for desk in PULSE.iter() {
        let strokes = strokes(desk);
        for strokes in
            strokes.chunk_by(|a, b| a.start / pattern(&controls) == b.start / pattern(&controls))
        {
            let has = |key| strokes.iter().any(|stroke| stroke.pitch.0 == key);
            assert!(!has(HAT) || !has(ECHOING_HAT));
            let kind = usize::from(has(HAT)) + 2 * usize::from(has(ECHOING_HAT));
            patterns[kind].push(strokes.len());
        }
    }
    let count = patterns.iter().map(Vec::len).sum::<usize>();
    let shares = patterns
        .each_ref()
        .map(|kind| kind.len() as f64 / count as f64);
    println!("patterns without hats, with hats and with echoing ones: {shares:.2?}");
    assert!(shares.iter().all(|&share| share > 0.1));
    let mean = |kind: &Vec<usize>| kind.iter().sum::<usize>() as f64 / kind.len() as f64;
    let [_, with_hats, echoing] = patterns.each_ref().map(mean);
    println!("strokes in one: {with_hats:.1} with hats, {echoing:.1} with echoing ones");
    assert!(echoing < with_hats * 0.6);
}

#[test]
fn cymbals_are_rare_and_lead_into_chords_and_sections() {
    let controls = Scene::Pulse.controls();
    let pattern = 8.0 * controls.tempo.samples_per_beat();
    let is_at = |time: u64, length: f64| {
        let away = time as f64 % length;
        away.min(length - away) < 2.0
    };
    let mut lengths = HashSet::new();
    let (mut crashes, mut into_chords, mut into_sections, mut minutes) = (0, 0, 0, 0);
    for desk in PULSE.iter() {
        let (cymbals, drums) = percussion(desk);
        let stretches = stretches(&drums);
        minutes += stretches.iter().map(|(a, b)| (b - a) / MINUTE).sum::<u64>();
        let chords: HashSet<_> = desk
            .events
            .iter()
            .filter(|timed| matches!(timed.event, Event::Harmony(_)))
            .map(|timed| timed.time.0)
            .collect();
        for cymbal in cymbals {
            if cymbal.pitch.0 == CRASH {
                crashes += 1;
                // The drums are thin then, so the first of them can come later.
                let begins =
                    |&(first, _): &(u64, u64)| cymbal.start.abs_diff(first) as f64 <= 2.0 * pattern;
                assert!(is_at(cymbal.start, pattern));
                assert!(is_at(cymbal.start, 32.0 * pattern) || stretches.iter().any(begins));
            } else {
                let beats = (cymbal.end - cymbal.start) as f64 / controls.tempo.samples_per_beat();
                assert!((2.9..8.1).contains(&beats), "{beats}");
                lengths.insert(beats.round() as u8);
                let leads_into_chord = chords.contains(&cymbal.end);
                into_chords += usize::from(leads_into_chord);
                into_sections += usize::from(!leads_into_chord);
                assert!(leads_into_chord || is_at(cymbal.end, 32.0 * pattern));
            }
        }
    }
    println!(
        "{crashes} crashes, {into_chords} reverse crashes into chords, {into_sections} into sections in {minutes} minutes"
    );
    assert!(crashes.min(into_chords).min(into_sections) >= 5);
    let all = crashes + into_chords + into_sections;
    assert!(
        (2..=5).contains(&(minutes as usize / all)),
        "{all} in {minutes} minutes"
    );
    assert!(lengths.len() >= 5, "{lengths:?}");
}

#[test]
fn stretches_begin_with_another_kit_unless_the_music_is_to_stay_as_it_is() {
    let kits = |desks: &[Desk]| {
        let events = desks.iter().flat_map(|desk| &desk.events);
        let changes = events.filter_map(|timed| match timed.event {
            Event::Instrument {
                element: Element::Percussion,
                instrument,
                ..
            } => Some(instrument),
            _ => None,
        });
        changes.collect::<Vec<_>>()
    };
    let mut controls = Scene::Pulse.controls();
    controls.temperature = amount(0);
    let cold = play(0, controls, 2 * 60);
    assert!(stretches(&strokes(&cold)).len() >= 4);
    assert_eq!(kits(&[cold]).len(), 1);
    let usual = kits(&PULSE);
    println!("{} kits in 16 hours", usual.len());
    // Every seed has a first one.
    assert!(usual.len() > 8 + 20);
    let allowed = Scene::Pulse.controls().instruments[Element::Percussion];
    let heard = usual.into_iter().collect::<HashSet<_>>();
    assert_eq!(heard, allowed.iter().collect(), "one is never chosen");
}

#[test]
fn restored_composer_and_preview_agree_on_when_a_stretch_ends_and_the_next_one_begins() {
    let mut desk = Desk::new(0, Scene::Pulse.controls());
    let mut preview = Composition::new(0, desk.controls);
    // What a stored state forgets stays lost, so it is found even if it takes minutes to be heard.
    while stretches(&strokes(&desk)).len() < 3 {
        assert!(desk.transport.time().0 < 3600 * SECOND, "nothing begins");
        let stored = postcard::to_allocvec(&desk.composer).expect("a composer can be stored");
        desk.composer = postcard::from_bytes::<Composer>(&stored).expect("a readable composer");
        desk.play(7);
    }
    let mut shown = Vec::new();
    preview.advance(desk.transport.time(), &mut shown);
    assert!(shown == desk.events, "the preview shows something else");
}

#[test]
fn the_tap_plays_halfway_through_every_bar_or_not_at_all() {
    // In every second bar, it was heard as a drum that is off the beat.
    let scene = Scene::Pulse.controls();
    let mut with_tap = 0;
    let mut count = 0;
    let plucked = [300, 600, 1000].map(|pulse| (BassStyle::Plucked, pulse));
    for (style, pulse) in plucked.into_iter().chain([(BassStyle::Long, 850)]) {
        let mut controls = scene;
        controls.bass_style = style;
        controls.pulse = amount(pulse);
        for desk in &[5, 6, 7].map(|seed| play(seed, controls, 60)) {
            (with_tap, count) = check_taps(desk, (with_tap, count));
        }
    }
    let (mut in_pulse, mut patterns) = (0, 0);
    for desk in PULSE.iter() {
        (in_pulse, patterns) = check_taps(desk, (in_pulse, patterns));
    }
    println!("{with_tap} of {count} patterns have a tap, and {in_pulse} of {patterns} in Pulse");
    assert!(with_tap * 5 > count && in_pulse * 4 > patterns);
}

/// Adds the patterns with a tap, and all patterns.
fn check_taps(desk: &Desk, (mut with_tap, mut count): (usize, usize)) -> (usize, usize) {
    let bars = by_bar(&strokes(desk), &desk.controls);
    let taps = |bar: u64| -> Vec<f64> {
        let strokes = bars.get(&bar).into_iter().flatten();
        let taps = strokes.filter(|&&(key, _)| key == TAP);
        taps.map(|&(_, beat)| beat).collect()
    };
    let patterns: HashSet<_> = bars.keys().map(|bar| bar / 2).collect();
    for pattern in patterns {
        // The last one may still be going on.
        if desk.transport.time().0 < (pattern + 1) * self::pattern(&desk.controls) {
            continue;
        }
        count += 1;
        let [first, second] = [0, 1].map(|bar| taps(2 * pattern + bar));
        with_tap += usize::from(!first.is_empty());
        let place = format!("{first:?} and {second:?} in bar {}", 2 * pattern);
        assert_eq!(first.len(), second.len(), "{place}");
        assert!(first.len() <= 1, "{place}");
        for beat in first.into_iter().chain(second) {
            assert!((beat - 2.0).abs() < 0.01, "{place}");
        }
    }
    (with_tap, count)
}
