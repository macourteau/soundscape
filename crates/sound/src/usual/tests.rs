use soundscape_engine::{
    audio::{Rate, StereoBlock},
    chance::Chance,
    element::Element,
    mixer::BusId,
    test_sound::{scaled, sine},
    time::SampleTime,
};
use tonemill::{Audio, ControlStep, audio::AudioIo, control::Core, graph::NodeId, node::Session};

use super::*;
use crate::{clock::Clock, own::OwnInstrument, player::STEP};

const PADS: BusId = BusId::Element(Element::Pads);

/// Lets the pads play a tone for some seconds, and returns the usual power after each step.
fn play(usual: &mut UsualLevel, peak: f32, seconds: f64, level: f32) -> Vec<f32> {
    let steps = scaled(sine(1_000.0, seconds), peak).map(|mut block| {
        let nothing = StereoBlock::SILENCE;
        for id in graph::buses() {
            let sound = if id == PADS { &block } else { &nothing };
            usual.measure(id, &sound.left, &sound.right);
        }
        let sum = [&mut block.left[..], &mut block.right[..]];
        let sum = sum.map(|side| {
            for sample in &mut *side {
                *sample *= level;
            }
            side
        });
        let level = |id| if id == PADS { level } else { 1.0 };
        usual.follow(sum, level).power
    });
    steps.collect()
}

#[test]
fn state_goes_on_after_it_was_stored() {
    let mut usual = usual_level(128.0, Rate::CLOCK);
    play(&mut usual, 0.1, 3.0, 0.5);
    let stored = postcard::to_allocvec(&usual).expect("it can be stored");
    let mut restored = postcard::from_bytes(&stored).expect("it can be read");
    let [first, second] = [&mut usual, &mut restored].map(|usual| play(usual, 0.2, 1.0, 0.7));
    assert_eq!(first, second);
}

#[test]
fn level_counts_at_once_and_a_pause_not_at_all() {
    let mut level = usual_level(128.0, Rate::CLOCK);
    let last = |powers: Vec<f32>| *powers.last().expect("some steps");
    let usual = last(play(&mut level, 0.1, 30.0, 1.0));
    assert!((usual / 0.005 - 1.0).abs() < 0.01, "{usual}");
    let turned_down = play(&mut level, 0.1, 0.1, 0.5)[0];
    assert!((turned_down / usual - 0.25).abs() < 0.01, "{turned_down}");
    let after_a_pause = last(play(&mut level, 0.0, 60.0, 1.0));
    assert!(
        (after_a_pause / usual - 1.0).abs() < 0.01,
        "{after_a_pause}"
    );
}

#[test]
fn memory_is_as_long_at_every_rate() {
    for hertz in [48_000, 192_000] {
        // Steps have as many samples at every rate, so there are more of them.
        let times = f64::from(hertz) / 48_000.0;
        let rate = Rate::new(hertz).expect("a rate in the range");
        let mut usual = usual_level(128.0 / times, rate);
        let last = |powers: Vec<f32>| *powers.last().expect("some steps");
        let before = last(play(&mut usual, 0.1, 100.0 * times, 1.0));
        let after = last(play(&mut usual, 0.2, 20.0 * times, 1.0));
        // The usual power is four times as high in the end.
        let way = (after - before) / (3.0 * before);
        assert!((way - 0.632).abs() < 0.02, "{hertz} Hz: {way}");
    }
}

struct Nobody;

impl AudioIo<f32> for Nobody {
    fn write(&mut self, _: NodeId, _: usize, _: Audio<'_, f32>) {}
}

#[test]
fn nothing_allocates_in_the_graph_without_instruments() {
    for hertz in [8_000, 48_000] {
        let clock = Clock::new(
            SampleTime(0),
            Rate::new(hertz).expect("a rate in the range"),
        );
        let step = ControlStep::new(STEP).expect("a power of two");
        let session = Session::new(clock.sample_rate()).with_step(step);
        let own = OwnInstrument {
            clock,
            chance: Chance::new(1),
        };
        let core = Core::new(session, graph::types(own));
        let (_control, mut audio) = core.start(&graph::without_instruments()).expect("a graph");
        let allocations = allocation_counter::measure(|| audio.compute(10_000, &mut Nobody));
        assert_eq!(allocations.count_total, 0, "{hertz} Hz");
    }
}
