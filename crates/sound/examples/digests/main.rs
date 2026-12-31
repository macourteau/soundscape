//! Prints a digest of every minute of the events, each stem and the output, and compares
//! what two builds have printed.
//!
//! ```sh
//! cargo run --release -p soundscape-sound --example digests > before.txt
//! cargo run --release -p soundscape-sound --example digests -- before.txt after.txt
//! ```
//!
//! Every scene plays at four rates, which takes about three minutes with six threads. `--jobs 6`
//! limits their number; otherwise there is one for each processor core.

#[path = "../../../engine/tests/common/mod.rs"]
mod common;
mod digest;

use std::{
    env,
    error::Error,
    fmt::Write,
    fs,
    process::ExitCode,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use common::{everything, listener::SECOND};
use digest::{Comparison, Digest};
use soundscape_engine::{
    Composition,
    audio::Rate,
    element::Element,
    instruments::InstrumentSet,
    mixer::BusId,
    scenes::{Change, ControlChange, Scene},
};
use soundscape_sound::Performer;

const USAGE: &str = "Usage: digests [--jobs N] | digests BEFORE AFTER";

/// The highest first: a piece takes about as long as it has samples, and the long ones should not
/// be left for the end.
const RATES: [u32; 4] = [192_000, 48_000, 44_100, 8_000];

const MINUTE: usize = 60 * SECOND;
const LENGTH: usize = 15 * MINUTE;
/// The blocks before which the listener chooses the next scene, and other instruments for every
/// element.
const NEXT_SCENE: usize = 5 * MINUTE;
const OTHER_INSTRUMENTS: usize = 9 * MINUTE;
/// The blocks before which a performer that goes on from the music alone takes the place of the first
/// one: during the scene change, while instruments turn into others, and at a moment like any other.
const RESUMED: [usize; 3] = [
    NEXT_SCENE + 12 * SECOND + 101,
    OTHER_INSTRUMENTS + 80 * SECOND + 7,
    13 * MINUTE + 20 * SECOND + 250,
];

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match run(&arguments.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

/// Plays or compares. Returns whether the comparison, if there is one, finds no difference.
fn run(arguments: &[&str]) -> Result<bool, Box<dyn Error>> {
    match arguments {
        [] => print!("{}", play_all(thread::available_parallelism()?.get())),
        ["--jobs", jobs] => print!("{}", play_all(jobs.parse::<usize>()?.max(1))),
        [before, after] => {
            let read = |path| fs::read_to_string(path).map_err(|error| format!("{path}: {error}"));
            let [before, after] = [read(*before)?, read(*after)?];
            let comparison = Comparison::new(&before, &after)?;
            print!("{comparison}");
            return Ok(comparison.is_same());
        }
        _ => return Err(USAGE.into()),
    }
    Ok(true)
}

/// Plays all pieces, some at a time, and returns their lines, always in the same order.
fn play_all(jobs: usize) -> String {
    let pieces: Vec<(Scene, u32)> = RATES
        .into_iter()
        .flat_map(|rate| Scene::ALL.map(|scene| (scene, rate)))
        .collect();
    let next = AtomicUsize::new(0);
    let play_some = || {
        let mut played = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(&(scene, rate)) = pieces.get(index) else {
                return played;
            };
            played.push((index, play(scene, rate)));
            eprintln!("Played {} at {rate} Hz", scene.name());
        }
    };
    let mut played: Vec<_> = thread::scope(|scope| {
        let threads: Vec<_> = (0..jobs).map(|_| scope.spawn(play_some)).collect();
        let threads = threads.into_iter();
        threads
            .flat_map(|thread| thread.join().expect("every piece can be played"))
            .collect()
    });
    played.sort_unstable_by_key(|(index, _)| *index);
    played.into_iter().map(|(_, lines)| lines).collect()
}

/// Plays one piece, and returns a line for every part of every minute.
fn play(scene: Scene, hertz: u32) -> String {
    let place = Scene::ALL.iter().position(|&other| other == scene);
    let place = place.expect("one of all scenes");
    let rate = Rate::new(hertz).expect("a rate in the range");
    let music = Composition::new(place as u32 + 1, scene.controls());
    let mut performer = Performer::with_stems(music, rate, |_| {});
    let stems: Vec<BusId> = performer.stems().collect();
    // In the order in which the sound passes them.
    let names = ["Events".to_owned()]
        .into_iter()
        .chain(stems.iter().map(|&stem| name(stem)))
        .chain(["Output".to_owned()]);
    let names: Vec<String> = names.collect();

    let mut lines = String::new();
    for minute in 0..LENGTH / MINUTE {
        let mut digests = vec![Digest::default(); names.len()];
        for block in minute * MINUTE..(minute + 1) * MINUTE {
            if block == NEXT_SCENE {
                let next = Scene::ALL[(place + 1) % Scene::ALL.len()];
                for change in everything(&next.controls()) {
                    performer
                        .apply(Change::Glide(change))
                        .expect("a valid change");
                }
            }
            if block == OTHER_INSTRUMENTS {
                change_instruments(&mut performer);
            }
            if RESUMED.contains(&block) {
                performer = Performer::with_stems(performer.composition().clone(), rate, |_| {});
            }
            performer.render();
            let sounds = stems.iter().map(|&stem| performer.stem(stem));
            let sounds = sounds.chain([performer.output()]);
            let (events, digests) = digests.split_first_mut().expect("the events come first");
            events.add_events(performer.events());
            for (digest, sound) in digests.iter_mut().zip(sounds) {
                digest.add_sound(sound);
            }
        }
        for (name, digest) in names.iter().zip(&digests) {
            writeln!(lines, "{} {hertz} {minute} {name} {digest}", scene.name())
                .expect("a text can always grow");
        }
    }
    lines
}

/// Takes away the instrument that each element has.
fn change_instruments(performer: &mut Performer) {
    let present = performer
        .composition()
        .moment()
        .expect("the music has begun")
        .instruments;
    for element in Element::ALL {
        let all = InstrumentSet::all_for(element);
        let allowed = present.iter().fold(all, InstrumentSet::without);
        performer
            .apply(ControlChange::Instruments { element, allowed })
            .expect("every element has several instruments");
    }
}

fn name(stem: BusId) -> String {
    match stem {
        BusId::Element(element) => format!("{element:?}"),
        shared => format!("{shared:?}"),
    }
}
