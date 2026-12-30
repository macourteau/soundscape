//! Seeks to moments all over a timeline with everything in it: the same music, and nearly the same
//! sound.
//!
//! Run with `--nocapture` to see the figures.

mod common;

use common::{Host, SECOND, brightness, level, power, seconds, tempo};
use soundscape_engine::{
    audio::StereoBlock,
    echo::LongEcho,
    element::Element,
    event::{Event, TimedEvent},
    scenes::Scene,
    time::SampleTime,
};
use soundscape_session::{Command, Session, Update, play};

/// In this piece, the pads turn into another instrument from 11:26 on. Meanwhile the long echo
/// repeats a phrase from 11:34 to 12:23.
const SEED: u32 = 3;
const LENGTH: usize = 800;

/// Seconds that are compared.
const COMPARED: usize = 10;

/// What is heard, and all that happens. The listener changes a few things on the way.
fn played() -> (Host, Vec<StereoBlock>, Vec<TimedEvent>) {
    let scene = Scene::Everyday;
    let name = Some(scene.name().to_owned());
    let mut host = Host::of(Session::new(SEED, scene.controls(), name, true));
    let still = Command::ChangeScene {
        name: Scene::Still.name().to_owned(),
        controls: None,
    };
    let mut sound = Vec::new();
    for (second, command) in [
        (95, Command::SetControl(brightness(700))),
        (140, Command::SetControl(tempo(66))),
        (200, Command::SetControl(tempo(60))),
        (333, Command::SetControl(level(Element::Bells, 700))),
        // While the pads turn into another instrument and the long echo repeats.
        (717, still),
        (725, Command::CancelSceneChange),
        (LENGTH, Command::StayLikeThis),
    ] {
        sound.extend(host.play_blocks(second * SECOND - sound.len()));
        host.tell(command);
    }
    let event = |update: &Update| match update {
        Update::Event(event) => Some(*event),
        _ => None,
    };
    let events = host.updates.iter().filter_map(event).collect();
    (host, sound, events)
}

fn has(events: &[TimedEvent], is: fn(&Event) -> bool) -> bool {
    events.iter().any(|timed| is(&timed.event))
}

#[test]
fn every_moment_comes_back_with_the_same_music() {
    let (host, sound, events) = played();
    // During the phrase and the change of the instrument, during the scene change, and after it was
    // cancelled. Then moments like any other, which fall anywhere between two snapshots.
    let chosen = [698, 720, 728].map(|second| second * SECOND);
    let others = (1..=16).map(|number| number * 12_347 * 7 % ((LENGTH - COMPARED) * SECOND));
    let mut differences = Vec::new();
    for block in chosen.into_iter().chain(others) {
        let from = SampleTime(block as u64 * 128);
        let to = from + seconds(COMPARED as u64).0;
        let mut approach = host.session.approach(from);
        let mut silent = 0;
        while !approach.has_arrived() {
            approach.step();
            silent += 1;
        }
        // What the long echo repeats there was played 16 seconds before. A silent run as short as
        // for everything else would miss it.
        assert!(
            block != chosen[1] || silent > 16 * SECOND,
            "{silent} blocks"
        );
        let arrival = approach.finish();
        let mut performer = arrival.performer.expect("something comes before it");
        assert_eq!((performer.time(), arrival.music.time()), (from, from));
        if chosen.contains(&block) {
            let in_force = arrival.music.playing().events(from);
            let morphs = |event: &Event| matches!(event, Event::Instrument { gradual: true, .. });
            let repeats = |event: &Event| matches!(event, Event::LongEcho(LongEcho::Opens { .. }));
            assert!(has(&in_force, morphs) && has(&in_force, repeats));
        }

        let (mut again, mut heard) = (Vec::new(), Vec::new());
        while performer.time() < to {
            play(&mut performer, &arrival.changes);
            again.extend_from_slice(performer.events());
            heard.push(performer.output().clone());
        }
        let first = events.iter().filter(|e| (from..to).contains(&e.time));
        assert!(again.iter().eq(first), "events from {from:?}");
        let before = &sound[block..block + COMPARED * SECOND];
        let difference = 10.0 * (power(&heard) / power(before)).log10();
        println!("{:.1} s: {difference:+.2} dB", block as f64 / SECOND as f64);
        assert!(difference.abs() < 2.0, "{difference} dB from {from:?}");
        differences.push(difference.abs());
    }
    let mean = differences.iter().sum::<f64>() / differences.len() as f64;
    println!("{mean:.2} dB on average");
    assert!(mean < 0.5, "{mean} dB");
}
