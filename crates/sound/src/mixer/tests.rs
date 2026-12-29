use std::collections::HashMap;

use soundscape_engine::{
    Transport,
    scenes::{Amount, LevelRange, Scene},
};
use tonemill::{graph::EdgeId, unit::Ratio};

use super::*;

/// Blocks in a second.
const SECOND: usize = 375;

/// A mixer, and what the core knows of it.
struct Desk {
    mixer: Mixer,
    now: Transport,
    controls: Controls,
    gains: HashMap<EdgeId, f64>,
}

impl Desk {
    fn new(controls: Controls) -> Self {
        let now = Transport::start(controls.tempo);
        Self {
            mixer: Mixer::new(Chance::new(1), &controls, now.time()),
            now,
            controls,
            gains: HashMap::new(),
        }
    }

    fn block(&mut self) {
        let block = WrittenBlock {
            start: self.now,
            events: &[],
            controls: self.controls,
        };
        let gains = &mut self.gains;
        self.mixer.follow(&block, |message| match message {
            Message::Gain(edge, Ratio(gain)) => {
                gains.insert(edge, gain);
            }
            // They belong to the equalizers.
            Message::Value(..) => {}
            other => panic!("{other:?} does not belong to the mixer"),
        });
        self.now = self.now.after_block();
    }

    /// The gain of an element in decibels.
    fn level(&self, element: Element) -> f64 {
        self.gain(BusId::Element(element))
    }

    /// The same for any bus.
    fn gain(&self, id: BusId) -> f64 {
        20.0 * self.gains[&graph::level(id)].log10()
    }
}

fn range(low: u16, high: u16) -> LevelRange {
    let amount = |value| Amount::try_from(value).expect("a valid amount");
    LevelRange::new(amount(low), amount(high)).expect("a valid range")
}

#[test]
fn level_goes_to_its_slider_softly_and_stays_there() {
    let mut controls = Scene::Everyday.controls();
    controls.levels[Element::Noise] = range(1000, 1000);
    let mut desk = Desk::new(controls);
    desk.block();
    assert!(desk.level(Element::Noise).abs() < 1e-6);
    // Half of the way is 12 dB down.
    desk.controls.levels[Element::Noise] = range(500, 500);
    for _ in 0..2 * SECOND {
        let before = desk.level(Element::Noise);
        desk.block();
        let step = before - desk.level(Element::Noise);
        assert!((0.0..0.25).contains(&step), "{step} dB in a block");
    }
    assert!((desk.level(Element::Noise) + 12.04).abs() < 0.01);
}

#[test]
fn level_makes_up_for_what_the_cut_beside_a_bass_takes() {
    let mut controls = Scene::Everyday.controls();
    controls.levels[Element::Bass] = range(0, 0);
    for element in [Element::Pads, Element::Noise] {
        controls.levels[element] = range(700, 700);
    }
    let mut desk = Desk::new(controls);
    desk.block();
    let [pads, noise] = [Element::Pads, Element::Noise].map(BusId::Element);
    let buses = [pads, noise, BusId::Reverb];
    let before = buses.map(|id| desk.gain(id));
    desk.controls.levels[Element::Bass] = range(300, 300);
    for _ in 0..20 * SECOND {
        desk.block();
    }
    let after = buses.map(|id| desk.gain(id));
    for (place, made_up) in [2.6, 0.0, 2.0].into_iter().enumerate() {
        let louder = after[place] - before[place];
        assert!((louder - made_up).abs() < 0.01, "{before:?} {after:?}");
    }
}

#[test]
fn level_wanders_within_its_range() {
    let mut controls = Scene::Everyday.controls();
    controls.levels[Element::Noise] = range(400, 800);
    let mut desk = Desk::new(controls);
    let mut levels = Vec::new();
    for _ in 0..1200 {
        for _ in 0..SECOND {
            desk.block();
        }
        levels.push(desk.level(Element::Noise));
    }
    let [low, high] = [0.4_f64, 0.8].map(|slider| 40.0 * slider.log10());
    let is_within = |level: &f64| (low - 0.1..high + 0.1).contains(level);
    assert!(levels.iter().all(is_within), "{levels:.1?}");
    let place = |level: &f64| (level - low) / (high - low);
    assert!(
        levels.iter().any(|level| place(level) < 0.3),
        "{levels:.1?}"
    );
    assert!(
        levels.iter().any(|level| place(level) > 0.7),
        "{levels:.1?}"
    );
}
