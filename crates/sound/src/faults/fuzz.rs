//! Plays random scenarios and makes those with a fault as small as they get.
//!
//! `cargo test` tries a few that are always the same. This tries new ones for ten minutes:
//!
//! ```sh
//! SOUNDSCAPE_FUZZ_MINUTES=10 cargo test -p soundscape-sound --lib long_fuzz_of_the_engine -- --ignored --nocapture
//! ```
//!
//! `long_fuzz_of_the_graph` does the same with the graph.
//!
//! After that it makes the worst of every kind and instrument simpler, which takes some minutes more.
//! It prints the seed it starts from, which `SOUNDSCAPE_FUZZ_SEED` takes to repeat a run. It fails if
//! something is not in [`KNOWN`].

use std::{
    env,
    num::NonZero,
    ops::Range,
    sync::Mutex,
    thread,
    time::{Duration, Instant, SystemTime},
};

use proptest::{
    collection::vec,
    prelude::*,
    sample::select,
    strategy::ValueTree,
    test_runner::{Config, RngAlgorithm, TestRng, TestRunner},
};

use super::{
    Finding, Kind, faults,
    scenario::{By, Scenario, amount},
};
use soundscape_engine::{
    element::Element,
    harmony::{Mode, PitchClass},
    instruments::{InstrumentId, InstrumentSet},
    scenes::{Amount, BassStyle, ControlChange, LevelRange, Scene},
    time::Tempo,
};

/// Seconds of a scenario.
const LENGTH: u32 = 20;

/// Simpler scenarios that are tried to find the smallest one with the same fault.
const ATTEMPTS: usize = 25;

/// What has a known fault.
#[derive(Debug, Clone, Copy)]
enum Has {
    TheMix,
    Any(Element),
    Only(InstrumentId),
    /// The tones of an element below 250 Hz, which are not tuned to the echoes.
    Low(Element),
}

impl Has {
    fn covers(self, fault: &Finding) -> bool {
        match self {
            Self::TheMix => fault.element.is_none(),
            Self::Any(element) => fault.element == Some(element),
            Self::Only(instrument) => fault.instrument == Some(instrument),
            Self::Low(element) => {
                fault.element == Some(element) && fault.hertz.is_some_and(|hertz| hertz < 250.0)
            }
        }
    }
}

/// Faults that are there and how strong they may be. The random pieces let them pass up to here.
/// Whoever repairs one takes it out.
const KNOWN: [(Kind, Has, f64); 17] = [
    // Two notes a semitone apart around middle C, as a major seventh chord has them.
    (Kind::Trill, Has::Any(Element::Pads), 0.45),
    // Their octave is stronger than the first partial of the other note, so neither gives way. If it did,
    // they would be over a decibel quieter in usual chords too.
    (Kind::Trill, Has::Only(InstrumentId::DistantHorns), 0.8),
    // A note against the end of the one before.
    (Kind::Trill, Has::Any(Element::Drone), 0.5),
    (Kind::Trill, Has::Any(Element::Leads), 0.4),
    // The same while the chord changes, 13 dB below the rest of its band.
    (Kind::Trill, Has::Any(Element::TunedNoise), 0.2),
    // Repeats of a muted note one after another, 30 dB below the rest of their band.
    (Kind::Trill, Has::Only(InstrumentId::Palmed), 0.3),
    // The same semitones, also between two elements. B and C beat 15 times a second, often as the third
    // harmonic of a bass on E and a note of the pads. Repairs were heard and declined (decision 430).
    (Kind::MixTrill, Has::TheMix, 0.85),
    // The two sides of noise have nothing to do with each other and do the same by chance.
    (Kind::ToneLostInMono, Has::Any(Element::TunedNoise), 13.5),
    (Kind::OctaveLostInMono, Has::Any(Element::TunedNoise), 9.5),
    // Two held notes share a partial, and what is in the middle of it happens to be opposite in them
    // for 20 seconds. Over some minutes it is 1 dB.
    (Kind::OctaveLostInMono, Has::Any(Element::Drone), 9.5),
    // While one short echo takes over from the other, no tuning suits both. Bars are not whole dotted
    // eighths, which leaves a repeat of the long echo a third of a cycle off, and the high-passes ahead
    // of the echoes turn tones near 250 Hz. A tone that has glided is at any place in its cycle. The
    // harmonics of a plucked bass are not tuned to the echo, of which it gets little.
    (Kind::Cancelled, Has::Any(Element::Bells), 15.0),
    (Kind::Cancelled, Has::Any(Element::Leads), 12.0),
    (Kind::Cancelled, Has::Any(Element::Bass), 9.5),
    // A repeat of a muted note fades as fast as the note, which has faded long before. This is 40 dB
    // below the whole mix.
    (Kind::Cancelled, Has::Only(InstrumentId::Palmed), 11.0),
    // The hum of a Bronze bell, about 15 dB or more below the whole mix.
    (Kind::Cancelled, Has::Low(Element::Bells), 23.0),
    // The filter closes past a harmonic after the start of a note, also of one alone.
    (Kind::Dropped, Has::Only(InstrumentId::Velvet), 14.0),
    // The knock of the hammer, 6 to 8 dB below its note.
    (Kind::Click, Has::Only(InstrumentId::GrandPiano), 6.5),
];

/// The same for the graph alone.
///
/// This is the measurement. It plays every second note alone, and in the pauses the graph lets the
/// swells of the instrument rest. The notes then have other levels than in the music.
const KNOWN_FROM_THE_GRAPH: [(Kind, Has, f64); 1] =
    [(Kind::Overlap, Has::Only(InstrumentId::Sub), 2.5)];

fn is_known(by: By, fault: &Finding) -> bool {
    let from_the_graph = match by {
        By::Engine => &[][..],
        By::Graph => &KNOWN_FROM_THE_GRAPH,
    };
    let mut known = KNOWN.iter().chain(from_the_graph);
    known
        .any(|&(kind, has, worst)| kind == fault.kind && has.covers(fault) && fault.amount <= worst)
}

fn any_amount() -> impl Strategy<Value = Amount> {
    (0_u16..=1000).prop_map(amount)
}

fn any_level() -> impl Strategy<Value = ControlChange> {
    let range = (0_u16..=1000, 0_u16..=1000);
    (select(&Element::ALL[..]), range).prop_map(|(element, (a, b))| {
        let range = LevelRange::new(amount(a.min(b)), amount(a.max(b)));
        ControlChange::Level {
            element,
            range: range.expect("a valid range"),
        }
    })
}

/// One instrument for its element.
fn any_instruments() -> impl Strategy<Value = ControlChange> {
    select(&InstrumentId::ALL[..]).prop_map(|id| ControlChange::Instruments {
        element: id.definition().element,
        allowed: [id].into_iter().collect::<InstrumentSet>(),
    })
}

fn any_change() -> impl Strategy<Value = ControlChange> {
    let key = (0_u8..12).prop_map(|key| PitchClass::try_from(key).expect("a pitch class"));
    let tempo = Tempo::MIN.milli_bpm()..=Tempo::MAX.milli_bpm();
    prop_oneof![
        8 => any_instruments(),
        4 => any_level(),
        1 => any_amount().prop_map(ControlChange::Brightness),
        1 => tempo.prop_map(|t| ControlChange::Tempo(Tempo::try_from(t).expect("a tempo"))),
        1 => any_amount().prop_map(ControlChange::Eventfulness),
        1 => any_amount().prop_map(ControlChange::Temperature),
        1 => any_amount().prop_map(ControlChange::Pulse),
        1 => select(&[BassStyle::Long, BassStyle::Plucked][..]).prop_map(ControlChange::BassStyle),
        1 => key.prop_map(ControlChange::Key),
        1 => select(&Mode::ALL[..]).prop_map(ControlChange::Mode),
        1 => any::<bool>().prop_map(ControlChange::KeyMayChange),
        1 => any::<bool>().prop_map(ControlChange::ModeMayChange),
        1 => any_amount().prop_map(ControlChange::Reverb),
        1 => any_amount().prop_map(ControlChange::Echo),
    ]
}

/// Any scenario. It shrinks towards a scene as it is. The seed and the start stay,
/// because another one is another piece and not a simpler one.
fn any_scenario() -> impl Strategy<Value = Scenario> {
    let scene = select(&Scene::ALL[..]);
    let start = (0_u32..40 * 60).no_shrink();
    (
        any::<u32>().no_shrink(),
        scene,
        vec(any_change(), 0..12),
        start,
    )
        .prop_map(move |(seed, scene, changes, start)| Scenario {
            seed,
            scene,
            changes,
            start,
            length: LENGTH,
        })
}

/// One random scenario, with everything needed to make it simpler.
fn draw(seed: u64, number: u64) -> impl ValueTree<Value = Scenario> {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(&seed.to_le_bytes());
    bytes[8..16].copy_from_slice(&number.to_le_bytes());
    let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &bytes);
    let mut runner = TestRunner::new_with_rng(Config::default(), rng);
    let tree = any_scenario().new_tree(&mut runner);
    tree.expect("a scenario can be drawn")
}

/// Looks for the simplest scenario that still has a fault of the same kind in the same instrument.
fn simplest(
    by: By,
    mut tree: impl ValueTree<Value = Scenario>,
    mut fault: Finding,
) -> (Scenario, Finding) {
    let mut scenario = tree.current();
    let mut is_simpler = tree.simplify();
    for _ in 0..ATTEMPTS {
        if !is_simpler {
            break;
        }
        let simpler = tree.current();
        let found = faults(&simpler.play(by));
        if let Some(same) = found.into_iter().find(|found| found.is_like(&fault)) {
            (scenario, fault) = (simpler, same);
            is_simpler = tree.simplify();
        } else {
            is_simpler = tree.complicate();
        }
    }
    (scenario, fault)
}

/// Tries scenarios that are always the same, so that no change fails by chance.
fn check(by: By, numbers: Range<u64>) {
    for number in numbers {
        let tree = draw(0, number);
        let found = faults(&tree.current().play(by));
        if let Some(&fault) = found.iter().find(|fault| !is_known(by, fault)) {
            let (scenario, fault) = simplest(by, tree, fault);
            panic!(
                "{by:?}, scenario {number}: {fault}\nTo hear it, or what the engine makes of it: \
                 {scenario}"
            );
        }
    }
}

// Several tests, so that they run side by side.

#[test]
fn first_random_pieces_have_no_new_faults_from_the_engine() {
    check(By::Engine, 0..3);
}

#[test]
fn second_random_pieces_have_no_new_faults_from_the_engine() {
    check(By::Engine, 3..6);
}

#[test]
fn third_random_pieces_have_no_new_faults_from_the_engine() {
    check(By::Engine, 6..9);
}

#[test]
fn fourth_random_pieces_have_no_new_faults_from_the_engine() {
    check(By::Engine, 9..12);
}

#[test]
fn random_pieces_have_no_new_faults_from_the_graph() {
    check(By::Graph, 0..3);
}

#[test]
#[ignore = "takes as many minutes as SOUNDSCAPE_FUZZ_MINUTES says"]
fn long_fuzz_of_the_engine() {
    long_fuzz(By::Engine);
}

#[test]
#[ignore = "takes as many minutes as SOUNDSCAPE_FUZZ_MINUTES says"]
fn long_fuzz_of_the_graph() {
    long_fuzz(By::Graph);
}

fn long_fuzz(by: By) {
    let number = |name: &str| {
        let value = env::var(name).ok()?;
        Some(value.parse::<u64>().expect("a whole number"))
    };
    let minutes = number("SOUNDSCAPE_FUZZ_MINUTES").unwrap_or(5);
    let seed = number("SOUNDSCAPE_FUZZ_SEED").unwrap_or_else(|| {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        now.expect("a clock after 1970").as_secs()
    });
    println!("SOUNDSCAPE_FUZZ_SEED={seed}");
    let end = Instant::now() + Duration::from_secs(minutes * 60);
    let tries = in_parallel((0..).take_while(|_| Instant::now() < end), |number| {
        (number, faults(&draw(seed, number).current().play(by)))
    });
    println!("{} scenarios", tries.len());

    // The strongest of its kind for every instrument, its scenario, and how many scenarios have one.
    let mut found: Vec<(Finding, u64, usize)> = Vec::new();
    for (number, faults) in tries {
        for fault in faults {
            match found.iter_mut().find(|(other, ..)| other.is_like(&fault)) {
                Some((worst, at, times)) => {
                    *times += 1;
                    if fault.amount > worst.amount {
                        (*worst, *at) = (fault, number);
                    }
                }
                None => found.push((fault, number, 1)),
            }
        }
    }
    let is_new = in_parallel(found.into_iter(), |(fault, number, times)| {
        let is_known = is_known(by, &fault);
        let (scenario, simple) = simplest(by, draw(seed, number), fault);
        let known = if is_known { "known" } else { "NEW" };
        println!(
            "\n{known}, {times} times, at worst in scenario {number}: {fault}\n  \
             simplest: {simple}\n  {scenario}"
        );
        !is_known
    });
    let new = is_new.into_iter().filter(|&is_new| is_new).count();
    assert!(new == 0, "{new} new faults");
}

/// Does some work for every item. One scenario keeps about four processors busy.
fn in_parallel<T: Send, R: Send>(
    items: impl Iterator<Item = T> + Send,
    work: impl Fn(T) -> R + Sync,
) -> Vec<R> {
    let processors = thread::available_parallelism().map_or(1, NonZero::get);
    let items = Mutex::new(items);
    let done = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..processors.div_ceil(4) {
            scope.spawn(|| {
                loop {
                    let next = items.lock().expect("no thread panics").next();
                    let Some(item) = next else { break };
                    let result = work(item);
                    done.lock().expect("no thread panics").push(result);
                }
            });
        }
    });
    done.into_inner().expect("no thread panics")
}
