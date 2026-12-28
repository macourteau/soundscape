//! What the shared echoes repeat, and when.
//!
//! Run with `--nocapture` to see the figures.

mod common;

use std::sync::LazyLock;

use common::{Desk, Played, SECOND, amount};
use soundscape_engine::{
    Engine,
    audio::BLOCK,
    echo::{LongEcho, Repeats, ShortEcho},
    element::Element,
    event::{Event, TimedEvent},
    harmony::{Mode, PitchClass},
    mixer::BusId,
    scenes::{ControlChange, Controls, Scene},
    time::Tempo,
};

/// The buses of the echoes.
const ECHOES: [BusId; 3] = [BusId::Echo, BusId::PingPongEcho, BusId::LongEcho];

/// A phrase that the long echo repeats.
#[derive(Debug, Clone)]
struct Phrase {
    element: Element,
    repeats: Repeats,
    opened: u64,
    notes: Vec<Played>,
    /// When the repeats start to fade out, if they do.
    ended: u64,
}

impl Phrase {
    fn bars(&self, tempo: Tempo) -> f64 {
        f64::from(self.repeats.delay) / tempo.samples_per_beat() / 4.0
    }

    /// Whether it ends before its last repeat does.
    fn is_cut_short(&self) -> bool {
        let last = self.notes.iter().map(|note| note.end).max();
        let repeats = u64::from(self.repeats.count) * u64::from(self.repeats.delay);
        last.is_some_and(|last| self.ended < last + repeats)
    }
}

/// Every phrase in the long echo so far.
fn phrases(desk: &Desk) -> Vec<Phrase> {
    let transcript = desk.transcript();
    let mut phrases: Vec<Phrase> = Vec::new();
    let mut open = None;
    for timed in &desk.events {
        let time = timed.time.0;
        match timed.event {
            Event::LongEcho(LongEcho::Opens { element, repeats }) => {
                assert!(open.is_none());
                if let Some(before) = phrases.last() {
                    // It has to fall silent before it listens again.
                    let silent = before.ended.saturating_add(2 * SECOND);
                    assert!(silent <= time, "one phrase at a time");
                }
                open = Some(phrases.len());
                phrases.push(Phrase {
                    element,
                    repeats,
                    opened: time,
                    notes: Vec::new(),
                    ended: u64::MAX,
                });
            }
            Event::LongEcho(change) => {
                assert!(open.is_some() || change == LongEcho::Ends, "closes once");
                if let Some(phrase) = open.take() {
                    let phrase = &mut phrases[phrase];
                    let of_phrase = |note: &&Played| (phrase.opened..time).contains(&note.start);
                    phrase.notes = transcript
                        .of(phrase.element)
                        .filter(of_phrase)
                        .copied()
                        .collect();
                }
                if change == LongEcho::Ends
                    && let Some(phrase) = phrases.last_mut()
                {
                    phrase.ended = time;
                }
            }
            _ => {}
        }
    }
    // The last one may still go on.
    phrases.truncate(phrases.len().saturating_sub(1));
    phrases
}

/// Fails if a repeat sounds together with a chord that it does not belong to. Notes count until
/// they have faded, as everywhere in the composer.
fn assert_repeats_fit(desk: &Desk) {
    let transcript = desk.transcript();
    let chords = transcript.chords();
    for phrase in phrases(desk) {
        // It takes two seconds to fall silent.
        let silent = phrase.ended.saturating_add(2 * SECOND);
        for note in &phrase.notes {
            for number in 1..=u64::from(phrase.repeats.count) {
                let later = number * u64::from(phrase.repeats.delay);
                let start = note.start + later;
                let end = (transcript.faded(note) + later).min(silent);
                for (index, (from, plan)) in chords.iter().enumerate() {
                    let to = chords.get(index + 1).map_or(u64::MAX, |(next, _)| *next);
                    let meets = start < end && *from < end && start < to;
                    assert!(
                        !meets || plan.chord.tones.contains(note.pitch.class()),
                        "{note:?}, repeat {number} of {phrase:?} in {plan:?}"
                    );
                }
            }
        }
    }
}

fn everyday() -> Controls {
    Scene::Everyday.controls()
}

fn play(seed: u32, controls: Controls, hours: u64) -> Desk {
    let mut desk = Desk::new(seed, controls);
    desk.play(hours * 3600);
    desk
}

/// Hours of the desks below.
const HOURS: u64 = 3;

/// The Everyday scene as it is.
static EVERYDAY: LazyLock<Desk> = LazyLock::new(|| play(3, everyday(), HOURS));

/// The same with as many events and changes as there can be.
static BUSIEST: LazyLock<Desk> = LazyLock::new(|| play(3, busiest(60), HOURS));

fn busiest(bpm: u32) -> Controls {
    let mut controls = everyday();
    controls.tempo = Tempo::from_bpm(bpm);
    controls.eventfulness = amount(1000);
    controls.temperature = amount(1000);
    controls
}

#[test]
fn long_repeats_fit_the_chords_they_meet() {
    // At half the tempo there are half as many phrases.
    let slow = play(3, busiest(30), 2 * HOURS);
    let mut controls = busiest(120);
    controls.eventfulness = everyday().eventfulness;
    let fast = play(3, controls, HOURS);
    for desk in [&EVERYDAY, &BUSIEST, &slow, &fast] {
        assert_repeats_fit(desk);
        let (all, tempo) = (phrases(desk), desk.controls.tempo);
        let share = |is: &dyn Fn(&Phrase) -> bool| {
            all.iter().filter(|phrase| is(phrase)).count() as f64 / all.len() as f64
        };
        let bars =
            [1.0, 2.0, 4.0].map(|bars| share(&|phrase| (phrase.bars(tempo) - bars).abs() < 0.01));
        let bells = share(&|phrase| phrase.element == Element::Bells);
        let per_hour = all.len() as f64 * (3600 * SECOND) as f64 / desk.transport.time().0 as f64;
        println!("{tempo:?}: {per_hour:.1} per hour, bars {bars:.2?}, bells {bells:.2}");
        assert!((8.0..35.0).contains(&per_hour), "now and then");
        assert!(bars.iter().all(|&share| share > 0.1), "{bars:?}");
        assert!((bars.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!((0.2..0.9).contains(&bells));
        assert!(all.iter().all(|phrase| !phrase.notes.is_empty()));
        // Nobody changed the harmony, so every phrase was sure to fit when it began.
        assert!(!all.iter().any(Phrase::is_cut_short));
    }
}

#[test]
fn repeats_that_no_longer_fit_fade_before_they_clash() {
    let changes = [
        ControlChange::Key(PitchClass::D.up(6)),
        ControlChange::Mode(Mode::Phrygian),
        ControlChange::Key(PitchClass::D.up(1)),
        ControlChange::Tempo(Tempo::from_bpm(90)),
        ControlChange::Mode(Mode::Lydian),
        ControlChange::Tempo(Tempo::from_bpm(45)),
    ];
    let mut cut_short = 0;
    for seed in 0..4 {
        // The more events, the sooner the next phrase begins.
        let mut controls = everyday();
        controls.eventfulness = amount(1000);
        let mut desk = Desk::new(seed, controls);
        let mut opened = 0;
        for change in changes.iter().cycle().take(30) {
            // The listener changes something right after a phrase has begun.
            while phrases_begun(&desk.events) == opened {
                desk.play(2);
            }
            opened = phrases_begun(&desk.events);
            desk.apply(*change).play(10);
        }
        assert_repeats_fit(&desk);
        let phrases = phrases(&desk).into_iter();
        cut_short += phrases.filter(Phrase::is_cut_short).count();
    }
    println!("{cut_short} phrases cut short");
    assert!(cut_short > 10);
}

fn phrases_begun(events: &[TimedEvent]) -> usize {
    let begins =
        |timed: &&TimedEvent| matches!(timed.event, Event::LongEcho(LongEcho::Opens { .. }));
    events.iter().filter(begins).count()
}

#[test]
fn short_echoes_take_turns_at_a_pace_that_the_temperature_sets() {
    let changes = |desk: &Desk| {
        let changes = desk.events.iter().filter_map(|timed| match timed.event {
            Event::ShortEcho(echo) => Some((timed.time.0, echo)),
            _ => None,
        });
        changes.collect::<Vec<_>>()
    };
    let usual = changes(&EVERYDAY);
    assert_eq!(usual[0].1, ShortEcho::PingPong);
    assert!(usual.windows(2).all(|pair| pair[0].1 != pair[1].1));
    let times: Vec<_> = [0]
        .into_iter()
        .chain(usual.iter().map(|change| change.0))
        .collect();
    let lengths = times.windows(2).map(|pair| (pair[1] - pair[0]) / SECOND);
    assert!(lengths.clone().all(|length| (240..=480).contains(&length)));
    assert!(lengths.clone().max() > lengths.min().map(|shortest| shortest + 120));
    let mut controls = everyday();
    controls.temperature = amount(0);
    assert_eq!(changes(&play(3, controls, 1)), []);
    let hot = changes(&BUSIEST).len();
    assert!(hot > usual.len() * 9 / 5, "{hot} and {}", usual.len());
}

/// A phrase of the Everyday scene and its seed. It begins early, so that there is little to render
/// before it, and there is time between its end and its first repeat.
static EXAMPLE: LazyLock<(u32, Phrase)> = LazyLock::new(|| example(1));

/// The first such phrase with at least this many notes.
fn example(notes: usize) -> (u32, Phrase) {
    let phrase = |seed| {
        let mut desk = Desk::new(seed, everyday());
        if phrases_begun(&desk.play(15).events) == 0 {
            return None;
        }
        let first = phrases(desk.play(600)).into_iter().next()?;
        let last = first.notes.iter().map(|note| note.end).max()?;
        let is_apart = last + SECOND < first.opened + u64::from(first.repeats.delay);
        (is_apart && first.notes.len() >= notes).then_some((seed, first))
    };
    (0..200).find_map(phrase).expect("some seed has one")
}

/// An engine of this seed that has played up to a time.
fn engine_at(seed: u32, controls: Controls, time: u64) -> Engine {
    let mut engine = Engine::new(seed, controls);
    while engine.time().0 < time {
        engine.render();
    }
    engine
}

#[test]
fn long_repeats_continue_exactly_from_a_snapshot_taken_before_them() {
    let (seed, phrase) = &*EXAMPLE;
    println!("seed {seed}: {phrase:?}");
    let last = phrase.notes.iter().map(|note| note.end).max();
    let between = last.expect("a note") + SECOND / 2;
    let first_repeat = phrase.opened + u64::from(phrase.repeats.delay);
    let mut original = engine_at(*seed, everyday(), between);
    let mut copy = Engine::restore(&original.snapshot()).expect("a readable snapshot");
    let mut loudest: f32 = 0.0;
    while original.time().0 < first_repeat + 8 * SECOND {
        assert!(
            original.time().0 >= first_repeat || loudest <= 1e-6,
            "too early"
        );
        assert_eq!(original.render(), copy.render());
        assert_eq!(original.events(), copy.events());
        assert_eq!(original.stem(BusId::LongEcho), copy.stem(BusId::LongEcho));
        loudest = loudest.max(original.stem(BusId::LongEcho).peak());
    }
    assert!(loudest > 1e-3, "{loudest}");
}

#[test]
fn long_repeats_come_back_from_the_music_alone() {
    let (seed, phrase) = example(3);
    println!("seed {seed}: {phrase:?}");
    let delay = u64::from(phrase.repeats.delay);
    let [first, .., last] = &phrase.notes[..] else {
        panic!("several notes");
    };
    // Before the phrase, and in the middle of it. Then the notes to come are repeated, but not what
    // still rings of the earlier ones. Without any repeat, the rest would be at 0 dB.
    for (joins, repeated, most) in [
        (first.start - SECOND, first, -20.0),
        (last.start - SECOND / 10, last, -10.0),
    ] {
        let mut original = engine_at(seed, everyday(), joins);
        let mut resumed = Engine::resume(original.composition().clone(), original.rate());
        for number in 1..=u64::from(phrase.repeats.count) {
            let (mut power, mut rest) = (0.0, 0.0);
            while original.time().0 < last.end + number * delay {
                original.render();
                resumed.render();
                if original.time().0 < repeated.start + number * delay {
                    continue;
                }
                let stems = [&original, &resumed].map(|engine| engine.stem(BusId::LongEcho));
                for (a, b) in stems[0].left.iter().zip(&stems[1].left) {
                    power += f64::from(*a).powi(2);
                    rest += f64::from(a - b).powi(2);
                }
            }
            let rest = 10.0 * (rest / power).log10();
            println!("joined at {joins}, repeat {number}: {rest:.1} dB");
            assert!(power > 0.01 && rest < most, "{power}, {rest} dB");
        }
    }
}

#[test]
fn stems_with_every_echo_add_up_to_the_mix() {
    let (seed, phrase) = &*EXAMPLE;
    let mut controls = everyday();
    controls.temperature = amount(1000);
    // While the sends are on their way from one short echo to the other, with something to repeat.
    let halfway = |seed| {
        let mut desk = Desk::new(seed, controls);
        let mut events = desk.play(125).events.iter();
        let change = events.find(|timed| matches!(timed.event, Event::ShortEcho(_)))?;
        let start = change.time.0 + 8 * SECOND;
        let is_repeated = |note: &Played| {
            matches!(note.element, Element::Bells | Element::Leads)
                && (start..start + SECOND).contains(&note.start)
        };
        let notes = desk.transcript().notes;
        notes.iter().any(is_repeated).then_some((seed, start))
    };
    let (early, start) = (0..100).find_map(halfway).expect("some seed has one");
    for (seed, controls, start, echoes) in [
        (early, controls, start, &ECHOES[..2]),
        (
            *seed,
            everyday(),
            phrase.opened + u64::from(phrase.repeats.delay) + SECOND,
            &ECHOES[2..],
        ),
    ] {
        let mut engine = engine_at(seed, controls, start);
        let mut loudest = [0.0_f32; 3];
        for _ in 0..4 * SECOND / BLOCK as u64 {
            engine.render();
            let mut left = [0.0; BLOCK];
            for id in engine.stems() {
                for (sum, sample) in left.iter_mut().zip(&engine.stem(id).left) {
                    *sum += sample;
                }
            }
            let pairs = left.iter().zip(&engine.mix().left);
            assert!({ pairs }.all(|(sum, mix)| (sum - mix).abs() < 1e-6));
            for (loudest, id) in loudest.iter_mut().zip(ECHOES) {
                *loudest = loudest.max(engine.stem(id).peak());
            }
        }
        for (id, loudest) in ECHOES.into_iter().zip(loudest) {
            assert!(!echoes.contains(&id) || loudest > 1e-4, "{id:?}: {loudest}");
        }
    }
}

#[test]
fn echo_control_scales_every_echo_and_changes_no_notes() {
    let (seed, phrase) = &*EXAMPLE;
    let play = |echo| {
        let mut controls = everyday();
        controls.echo = amount(echo);
        let mut engine = Engine::new(*seed, controls);
        let mut events = Vec::new();
        let mut loudest = [0.0_f32; 3];
        while engine.time().0 < phrase.opened + u64::from(phrase.repeats.delay) + 5 * SECOND {
            engine.render();
            events.extend_from_slice(engine.events());
            for (loudest, id) in loudest.iter_mut().zip(ECHOES) {
                *loudest = loudest.max(engine.stem(id).peak());
            }
        }
        (events, loudest)
    };
    let (events, silent) = play(0);
    let (same, quiet) = play(300);
    let (also, loud) = play(900);
    assert!(events == same && events == also);
    assert_eq!(phrases_begun(&events), phrases_begun(&also));
    assert!(phrases_begun(&events) > 0);
    assert_eq!(silent, [0.0; 3]);
    let [steady, long] = [0, 2].map(|index| loud[index] / quiet[index]);
    assert!(steady > 1.4, "{quiet:?} {loud:?}");
    assert!((long / steady - 1.0).abs() < 0.01, "{quiet:?} {loud:?}");
}
