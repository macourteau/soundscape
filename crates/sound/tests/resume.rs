//! A performer that goes on from the music alone soon sounds like one that was never interrupted.
//!
//! Run with `--nocapture` to see the figures.

#[path = "../../engine/tests/common/mod.rs"]
mod common;

use common::{SECOND, amount, everything, level};
use soundscape_engine::{
    Composition,
    audio::{BLOCK, Rate, StereoBlock},
    echo::{LongEcho, ShortEcho},
    element::Element,
    event::Event,
    mixer::BusId,
    scenes::{Change, ControlChange, Scene},
    time::SampleTime,
};
use soundscape_sound::Performer;

/// In this piece, the pads turn into another instrument from 11:26 to 14:26. Meanwhile the long echo
/// repeats a phrase from 11:34 to 12:23, and until 11:40 the short echo is the ping-pong one.
const SEED: u32 = 3;

/// The listener changes the scene here and cancels that a little later, during both.
const SCENE_CHANGE: u64 = 717;
const CANCELLED: u64 = 725;

/// How long a performer plays silently.
const LEAD: u64 = 10;
/// The same while the long echo repeats.
const LONG_LEAD: u64 = 40;

/// Seconds that are compared.
const COMPARED: u64 = 10;

/// What the listener does before a block is written.
fn listen(music: &mut Composition) {
    let time = music.time().0;
    let scene = match time / SECOND {
        SCENE_CHANGE => Scene::Still,
        CANCELLED => Scene::Everyday,
        _ => return,
    };
    if time.is_multiple_of(SECOND) {
        for change in everything(&scene.controls()) {
            music.apply(Change::Glide(change)).expect("a valid change");
        }
    }
}

/// The music at the start of a second.
fn music_at(second: u64) -> Composition {
    let mut music = Composition::new(SEED, Scene::Everyday.controls());
    while music.time().0 < second * SECOND {
        listen(&mut music);
        music.write();
    }
    music
}

/// Plays from a second to another one. Returns the power of the output and of each stem in every
/// second.
fn play(from: u64, to: u64) -> Vec<Vec<f64>> {
    let mut performer = Performer::with_stems(music_at(from), Rate::CLOCK, listen);
    let stems: Vec<BusId> = performer.stems().collect();
    let mut seconds = Vec::new();
    for second in from..to {
        let mut powers = vec![0.0; stems.len() + 1];
        while performer.time() < SampleTime((second + 1) * SECOND) {
            performer.render_with(listen);
            let stems = stems.iter().map(|&stem| performer.stem(stem));
            let sounds = [performer.output()].into_iter().chain(stems);
            for (sum, sound) in powers.iter_mut().zip(sounds) {
                *sum += power(sound);
            }
        }
        seconds.push(powers);
    }
    assert_eq!(performer.take_faults(), [""; 0]);
    seconds
}

fn power(sound: &StereoBlock) -> f64 {
    let samples = sound.left.iter().chain(&sound.right);
    samples.map(|&sample| f64::from(sample).powi(2)).sum()
}

/// How loud a stem gets in the first moments of a performer that goes on from this music, without what
/// is late.
fn begins(music: Composition, stem: BusId) -> f32 {
    let mut performer = Performer::with_stems(music, Rate::CLOCK, |_| {});
    (0..SECOND as usize / BLOCK / 20).fold(0.0, |peak: f32, _| {
        performer.render();
        peak.max(performer.stem(stem).peak())
    })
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
    let original = play(begins, 746 + COMPARED);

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
        let music = music_at(moment);
        assert!(what.iter().all(|&is| has(&music, is)));
        let sum = |seconds: &[Vec<f64>]| -> Vec<f64> {
            let parts = 0..seconds[0].len();
            parts
                .map(|part| seconds.iter().map(|powers| powers[part]).sum())
                .collect()
        };
        let again = sum(&play(moment - lead, moment + COMPARED)[lead as usize..]);
        let first = (moment - begins) as usize;
        let first = sum(&original[first..first + COMPARED as usize]);
        // What is 50 dB below the output is heard by nobody.
        let floor = 1e-5 * first[0];
        let levels = again.iter().zip(&first);
        let difference =
            |(again, first): (&f64, &f64)| 10.0 * ((again + floor) / (first + floor)).log10();
        let differences: Vec<f64> = levels.map(difference).collect();
        println!("output at {moment} s: {:+.2} dB", differences[0]);
        assert!(differences[0].abs() < 1.0, "output at {moment}");
        let stems = Performer::with_stems(music, Rate::CLOCK, |_| {});
        for (stem, difference) in stems.stems().zip(&differences[1..]) {
            println!("  {stem:?}: {difference:+.2} dB");
            assert!(difference.abs() < tolerance(stem), "{stem:?} at {moment}");
        }
    }
}

#[test]
fn a_scene_change_goes_on_at_the_levels_of_that_moment() {
    let element = Element::Noise;
    let mut gliding = music_at(25);
    let off = level(element, 0);
    gliding.apply(Change::Glide(off)).expect("a valid change");
    for _ in 0..8 * SECOND as usize / BLOCK {
        gliding.write();
    }
    // The same music, but its level stays where it is.
    let mut steady = gliding.clone();
    let range = gliding.steering().current(gliding.time()).levels[element];
    assert!(range.high() < amount(1000) && range.low() > amount(0));
    steady
        .apply(ControlChange::Level { element, range })
        .expect("a valid change");
    let [gliding, steady] = [gliding, steady].map(|music| begins(music, BusId::Element(element)));
    assert!(
        (0.9..1.1).contains(&(gliding / steady)),
        "{gliding} {steady}"
    );
}

#[test]
fn earlier_reverb_is_left_behind() {
    let music = music_at(25);
    let mut original = Performer::with_stems(music_at(5), Rate::CLOCK, |_| {});
    while original.time() < music.time() {
        original.render();
    }
    let mut joined = Performer::with_stems(music, Rate::CLOCK, |_| {});
    original.render();
    joined.render();
    assert!(original.stem(BusId::Reverb).peak() > 1e-3);
    assert!(joined.stem(BusId::Reverb).peak() <= 0.0);
}
