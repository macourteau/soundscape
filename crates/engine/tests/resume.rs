//! An engine that goes on from the music alone soon sounds like one that was never interrupted.
//!
//! Run with `--nocapture` to see the figures.

mod common;

use common::{SECOND, everything};
use soundscape_engine::{
    Composition, Engine,
    audio::{Rate, StereoBlock},
    echo::{LongEcho, ShortEcho},
    element::Element,
    event::Event,
    mixer::BusId,
    scenes::{Change, Scene},
    time::SampleTime,
};

/// In this piece, the pads turn into another instrument from 11:26 to 14:26. Meanwhile the long echo
/// repeats a phrase from 11:34 to 12:23, and until 11:40 the short echo is the ping-pong one.
const SEED: u32 = 3;

/// The listener changes the scene here and cancels that a little later, during both.
const SCENE_CHANGE: u64 = 717;
const CANCELLED: u64 = 725;

/// How long an engine plays silently.
const LEAD: u64 = 10;
/// The same while the long echo repeats.
const LONG_LEAD: u64 = 40;

/// Seconds that are compared.
const COMPARED: u64 = 10;

/// What the listener does before this second begins.
fn listen(engine: &mut Engine, second: u64) {
    let scene = match second {
        SCENE_CHANGE => Scene::Still,
        CANCELLED => Scene::Everyday,
        _ => return,
    };
    for change in everything(&scene.controls()) {
        engine.apply(Change::Glide(change)).expect("a valid change");
    }
}

/// Plays up to a second. Returns the power of the mix and each stem from `from` on.
fn play(engine: &mut Engine, from: u64, to: u64) -> Vec<f64> {
    let stems: Vec<BusId> = engine.stems().collect();
    let mut powers = vec![0.0; stems.len() + 1];
    while engine.time().0 < to * SECOND {
        let second = engine.time().0 / SECOND;
        if engine.time().0.is_multiple_of(SECOND) {
            listen(engine, second);
        }
        engine.render();
        if second >= from {
            let stems = stems.iter().map(|&stem| engine.stem(stem));
            let sounds = [engine.output()].into_iter().chain(stems);
            for (sum, sound) in powers.iter_mut().zip(sounds) {
                *sum += power(sound);
            }
        }
    }
    powers
}

fn power(sound: &StereoBlock) -> f64 {
    let samples = sound.left.iter().chain(&sound.right);
    samples.map(|&sample| f64::from(sample).powi(2)).sum()
}

fn has(music: &Composition, is: fn(&Event) -> bool) -> bool {
    let in_force = music.playing().events(music.time());
    in_force.iter().any(|timed| is(&timed.event))
}

/// How far a stem may be from its level the first time, in dB. Held notes begin again and then
/// swell in their own way.
fn tolerance(stem: BusId) -> f64 {
    match stem {
        BusId::Element(Element::Drone | Element::Pads | Element::TunedNoise) => 6.0,
        // It answers to them.
        BusId::Reverb => 3.0,
        _ => 1.0,
    }
}

#[test]
fn every_stem_soon_is_as_loud_as_without_a_seek() {
    // The original has more than a minute until the first moment. By then it sounds as if it had
    // played since the beginning.
    let begins = 560;
    let mut music = Composition::new(SEED, Scene::Everyday.controls());
    music.advance(SampleTime(begins * SECOND), &mut Vec::new());
    let mut original = Engine::resume(music, Rate::CLOCK);
    let mut states = Vec::new();

    let morphs = |event: &Event| matches!(event, Event::Instrument { gradual: true, .. });
    let ping_pong = |event: &Event| matches!(event, Event::ShortEcho(ShortEcho::PingPong));
    let repeats = |event: &Event| matches!(event, Event::LongEcho(LongEcho::Opens { .. }));
    for (moment, lead, what) in [
        (650, LEAD, &[ping_pong as fn(&Event) -> bool][..]),
        (697, LONG_LEAD, &[ping_pong, repeats, morphs]),
        // Just after the scene change was cancelled.
        (728, LONG_LEAD, &[repeats, morphs]),
        (746, LEAD, &[morphs]),
    ] {
        while original.time().0 < moment * SECOND {
            states.push(original.composition().snapshot());
            let next = original.time().0 / SECOND + 1;
            play(&mut original, next, next);
        }
        assert!(what.iter().all(|&is| has(original.composition(), is)));
        let state = &states[(moment - lead - begins) as usize];
        let state = Composition::restore(state).expect("a readable snapshot");
        let mut resumed = Engine::resume(state, original.rate());

        let (from, to) = (moment, moment + COMPARED);
        let again = play(&mut resumed, from, to);
        let first = play(&mut original.clone(), from, to);
        // What is 50 dB below the mix is heard by nobody.
        let floor = 1e-5 * first[0];
        let levels = again.iter().zip(&first);
        let difference =
            |(again, first): (&f64, &f64)| 10.0 * ((again + floor) / (first + floor)).log10();
        let differences: Vec<f64> = levels.map(difference).collect();
        println!("mix at {moment} s: {:+.2} dB", differences[0]);
        assert!(differences[0].abs() < 1.0, "mix at {moment}");
        for (stem, difference) in original.stems().zip(&differences[1..]) {
            println!("  {stem:?}: {difference:+.2} dB");
            assert!(difference.abs() < tolerance(stem), "{stem:?} at {moment}");
        }
    }
}
