//! The engine plays the same music, and makes the same sound, at every rate.

mod common;

use common::{
    amount,
    listener::{SECOND, listen},
};
use soundscape_engine::{
    Engine,
    audio::{Rate, SAMPLE_RATE},
    element::Element,
    event::Event,
    instruments::InstrumentId,
    mixer::BusId,
    scenes::{ControlChange, LevelRange, Scene},
    time::Tempo,
};

#[test]
fn every_rate_has_the_same_events_at_the_same_times() {
    let engine = |rate| Engine::at_rate(7, Scene::Pulse.controls(), rate);
    let mut usual = engine(Rate::CLOCK);
    let others = [Rate::LOWEST, 44_100, Rate::HIGHEST];
    let mut others = others.map(|hertz| engine(Rate::new(hertz).expect("a rate in the range")));
    let mut notes = 0;
    // The listener changes each control once.
    for block in 0..25 * SECOND {
        for engine in others.iter_mut().chain([&mut usual]) {
            if block % SECOND == 0 {
                listen(engine, block / SECOND);
            }
            engine.render();
        }
        for other in &others {
            assert_eq!(other.events(), usual.events(), "block {block}");
            assert!(other.output().peak().is_finite(), "block {block}");
        }
        let events = usual.events().iter();
        notes += events
            .filter(|timed| matches!(timed.event, Event::NoteOn(_)))
            .count();
    }
    assert!(notes > 30, "{notes}");
}

/// Instruments without noise, which would differ from one rate to the next.
const STEADY: [(Element, InstrumentId); 3] = [
    (Element::Drone, InstrumentId::SlowOrgan),
    (Element::Pads, InstrumentId::WarmAnalogue),
    (Element::Bass, InstrumentId::Rubber),
];

const STEMS: [BusId; 5] = [
    BusId::Element(Element::Drone),
    BusId::Element(Element::Pads),
    BusId::Element(Element::Bass),
    BusId::Reverb,
    BusId::Echo,
];

/// The left side of [`STEMS`] at every tick, while [`STEADY`] instruments play and the tempo
/// glides. The rate has some whole number of samples for each tick.
fn stems(samples: u32) -> [Vec<f32>; STEMS.len()] {
    let mut controls = Scene::Everyday.controls();
    for element in Element::ALL {
        let playing = STEADY.iter().find(|(of, _)| *of == element);
        let level = playing.map_or(0, |&(_, id)| {
            controls.instruments[element] = [id].into_iter().collect();
            800
        });
        controls.levels[element] =
            LevelRange::new(amount(0), amount(level)).expect("a valid range");
    }
    let rate = Rate::new(samples * SAMPLE_RATE).expect("a rate in the range");
    let mut engine = Engine::at_rate(3, controls, rate);
    let faster = ControlChange::Tempo(Tempo::MAX);
    engine.apply(faster).expect("a valid change");
    let late = engine.mix_latency();
    let mut heard = STEMS.map(|_| Vec::new());
    for _ in 0..30 * SECOND {
        engine.render();
        for (heard, &id) in heard.iter_mut().zip(&STEMS) {
            heard.extend_from_slice(&engine.stem(id).left);
        }
    }
    heard.map(|heard| {
        let on_time = heard[late..].iter().step_by(samples as usize);
        on_time.copied().collect()
    })
}

#[test]
fn steady_sounds_and_echoes_are_the_same_sample_for_sample() {
    let power = |samples: &mut dyn Iterator<Item = f32>| -> f64 {
        samples.map(|sample| f64::from(sample).powi(2)).sum()
    };
    let [usual, other] = [1, 2].map(stems);
    for ((id, usual), other) in STEMS.iter().zip(usual).zip(other) {
        let wrong = power(&mut usual.iter().zip(&other).map(|(a, b)| a - b));
        let error = 10.0 * (wrong / power(&mut usual.iter().copied())).log10();
        assert!(error < -45.0, "{id:?}: {error} dB");
    }
}
