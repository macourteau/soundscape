//! Plays random scenarios and makes those with a fault as small as they get.
//!
//! `cargo test` tries a few that are always the same. This tries new ones for ten minutes:
//!
//! ```sh
//! SOUNDSCAPE_FUZZ_MINUTES=10 cargo test -p soundscape-engine --lib long_fuzz -- --ignored --nocapture
//! ```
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
    scenario::{Scenario, amount},
};
use crate::{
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

/// Faults that are there and how strong they may be. The random pieces let them pass up to here.
/// Whoever repairs one takes it out.
const KNOWN: [(Kind, Option<Element>, f64); 9] = [
    // Two notes a semitone apart around middle C, as a major seventh chord has them.
    (Kind::Trill, Some(Element::Pads), 0.45),
    // A note against the end of the one before.
    (Kind::Trill, Some(Element::Drone), 0.5),
    (Kind::Trill, Some(Element::Leads), 0.4),
    // The same semitones, also between two elements.
    (Kind::MixTrill, None, 0.6),
    // The two sides of noise have nothing to do with each other and do the same.
    (Kind::ToneLostInMono, Some(Element::TunedNoise), 12.5),
    // The repeats of the echo are in step with a tone, but the reverb is not: as in a room, it comes
    // back at any phase and a different one on each side. Nor is a note in step with what still
    // sounds of an earlier one at the same pitch. The harmonics of a plucked bass are not tuned to
    // the echo, of which it gets little. The deepest of these come late, when the note itself has
    // lost 30 dB.
    (Kind::Cancelled, Some(Element::Bells), 18.0),
    (Kind::Cancelled, Some(Element::Leads), 11.0),
    (Kind::Cancelled, Some(Element::Bass), 11.5),
    // Notes that begin while the one before still sounds, as they should.
    (Kind::Overlap, Some(Element::Drone), 4.0),
];

fn is_known(fault: &Finding) -> bool {
    KNOWN.iter().any(|&(kind, element, worst)| {
        (kind, element) == (fault.kind, fault.element) && fault.amount <= worst
    })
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
fn simplest(mut tree: impl ValueTree<Value = Scenario>, mut fault: Finding) -> (Scenario, Finding) {
    let mut scenario = tree.current();
    let mut is_simpler = tree.simplify();
    for _ in 0..ATTEMPTS {
        if !is_simpler {
            break;
        }
        let simpler = tree.current();
        let found = faults(&simpler.play());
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
fn check(numbers: Range<u64>) {
    for number in numbers {
        let tree = draw(0, number);
        let found = faults(&tree.current().play());
        if let Some(&fault) = found.iter().find(|fault| !is_known(fault)) {
            let (scenario, fault) = simplest(tree, fault);
            panic!("scenario {number}: {fault}\nTo hear it: {scenario}");
        }
    }
}

// Four tests, so that they run side by side.

#[test]
fn first_random_pieces_have_no_new_faults() {
    check(0..3);
}

#[test]
fn second_random_pieces_have_no_new_faults() {
    check(3..6);
}

#[test]
fn third_random_pieces_have_no_new_faults() {
    check(6..9);
}

#[test]
fn fourth_random_pieces_have_no_new_faults() {
    check(9..12);
}

#[test]
#[ignore = "takes as many minutes as SOUNDSCAPE_FUZZ_MINUTES says"]
fn long_fuzz() {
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
        (number, faults(&draw(seed, number).current().play()))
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
        let is_known = is_known(&fault);
        let (scenario, simple) = simplest(draw(seed, number), fault);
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
