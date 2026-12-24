//! What the shared echoes repeat, and when.
//!
//! Run with `--nocapture` to see the figures.

mod common;

use common::{Desk, Played, SECOND, amount};
use soundscape_engine::{
    Engine,
    audio::BLOCK,
    echo::{LongEcho, Repeats, ShortEcho},
    element::Element,
    event::{Event, TimedEvent},
    harmony::{Mode, PitchClass},
    instruments::InstrumentId,
    mixer::BusId,
    scenes::{ControlChange, Controls, Scene},
    time::Tempo,
};

const SEEDS: u32 = 8;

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
                    assert!(before.ended <= time, "one phrase at a time");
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
    let tail = |element| {
        let ids = InstrumentId::ALL.into_iter().map(InstrumentId::definition);
        let releases = ids
            .filter(|of| of.element == element)
            .map(|of| of.profile.release);
        (releases.fold(f32::MAX, f32::min) * SECOND as f32) as u64
    };
    let chords = desk.transcript().chords();
    for phrase in phrases(desk) {
        // It takes two seconds to fall silent.
        let silent = phrase.ended.saturating_add(2 * SECOND);
        for note in &phrase.notes {
            for number in 1..=u64::from(phrase.repeats.count) {
                let later = number * u64::from(phrase.repeats.delay);
                let start = note.start + later;
                let end = (note.end + tail(phrase.element) + later).min(silent);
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

#[test]
fn long_repeats_fit_the_chords_they_meet() {
    let settings = [
        (60, 460, 420),
        (60, 1000, 1000),
        (30, 1000, 1000),
        (120, 460, 1000),
    ];
    for (bpm, eventfulness, temperature) in settings {
        let mut controls = everyday();
        controls.tempo = Tempo::from_bpm(bpm);
        controls.eventfulness = amount(eventfulness);
        controls.temperature = amount(temperature);
        let mut all = Vec::new();
        for seed in 0..SEEDS {
            let mut desk = Desk::new(seed, controls);
            desk.play(3600);
            assert_repeats_fit(&desk);
            all.extend(phrases(&desk));
        }
        let share = |is: &dyn Fn(&Phrase) -> bool| {
            all.iter().filter(|phrase| is(phrase)).count() as f64 / all.len() as f64
        };
        let bars = [1.0, 2.0, 4.0]
            .map(|bars| share(&|phrase| (phrase.bars(controls.tempo) - bars).abs() < 0.01));
        let bells = share(&|phrase| phrase.element == Element::Bells);
        let per_hour = all.len() as f64 / f64::from(SEEDS);
        println!("{bpm} BPM: {per_hour:.1} per hour, bars {bars:.2?}, bells {bells:.2}");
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
    for seed in 0..SEEDS {
        let mut desk = Desk::new(seed, everyday());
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
    let changes = |temperature| {
        let mut controls = everyday();
        controls.temperature = amount(temperature);
        let mut desk = Desk::new(3, controls);
        desk.play(5 * 3600);
        let changes = desk.events.iter().filter_map(|timed| match timed.event {
            Event::ShortEcho(echo) => Some((timed.time.0, echo)),
            _ => None,
        });
        changes.collect::<Vec<_>>()
    };
    let usual = changes(420);
    assert_eq!(usual[0].1, ShortEcho::PingPong);
    assert!(usual.windows(2).all(|pair| pair[0].1 != pair[1].1));
    let times: Vec<_> = [0]
        .into_iter()
        .chain(usual.iter().map(|change| change.0))
        .collect();
    let lengths = times.windows(2).map(|pair| (pair[1] - pair[0]) / SECOND);
    assert!(lengths.clone().all(|length| (240..=480).contains(&length)));
    assert!(lengths.clone().max() > lengths.min().map(|shortest| shortest + 120));
    let [cold, hot] = [0, 840].map(|temperature| changes(temperature).len());
    assert_eq!(cold, 0);
    assert!(hot > usual.len() * 9 / 5, "{hot} and {}", usual.len());
}

/// A phrase of the Everyday scene and its seed. The phrase begins within ten minutes, and there is
/// time between its end and its first repeat.
fn example() -> (u32, Phrase) {
    let phrase = |seed| {
        let mut desk = Desk::new(seed, everyday());
        let found = phrases(desk.play(600)).into_iter().find(|phrase| {
            let last = phrase.notes.iter().map(|note| note.end).max();
            last.is_some_and(|last| last + SECOND < phrase.opened + u64::from(phrase.repeats.delay))
        });
        Some((seed, found?))
    };
    (0..).find_map(phrase).expect("some seed has one")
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
    let (seed, phrase) = example();
    println!("seed {seed}: {phrase:?}");
    let last = phrase.notes.iter().map(|note| note.end).max();
    let between = last.expect("a note") + SECOND / 2;
    let first_repeat = phrase.opened + u64::from(phrase.repeats.delay);
    let mut original = engine_at(seed, everyday(), between);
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
fn stems_with_every_echo_add_up_to_the_mix() {
    let (seed, phrase) = example();
    // While the sends are on their way from one short echo to the other.
    let mut controls = everyday();
    controls.temperature = amount(1000);
    let changes = |timed: &&TimedEvent| matches!(timed.event, Event::ShortEcho(_));
    let mut desk = Desk::new(seed, controls);
    let change = desk
        .play(300)
        .events
        .iter()
        .find(changes)
        .map(|timed| timed.time.0);
    let change = change.expect("a change of the short echo");
    for (controls, start, echoes) in [
        (controls, change + 8 * SECOND, &ECHOES[..2]),
        (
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
    let (seed, phrase) = example();
    let play = |echo| {
        let mut controls = everyday();
        controls.echo = amount(echo);
        let mut engine = Engine::new(seed, controls);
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
    for index in [0, 2] {
        assert!(
            (loud[index] / quiet[index] - 3.0).abs() < 0.01,
            "{quiet:?} {loud:?}"
        );
    }
}
