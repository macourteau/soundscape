use std::f64::consts::TAU;

use soundscape_engine::{
    Composition,
    audio::{BLOCK, Rate, SAMPLE_RATE},
    element::Element,
    mixer::{BusId, room},
    scenes::{ControlChange, Controls, Scene},
    test_sound::{Recording, each, level_at, swing},
};

use crate::{
    Performer,
    graph::{self, Tap},
    stage::{RATES, Stage, at_rates, fixed, instrument, only, playing, quality},
};

/// Blocks in a second.
const SECOND: usize = SAMPLE_RATE as usize / BLOCK;

/// The controls with every level this many times as high, as far as the sliders go.
fn louder(mut controls: Controls, times: f32) -> Controls {
    for element in Element::ALL {
        let level = f32::from(controls.levels[element].high().thousandths()) * times;
        controls.levels[element] = fixed(level.min(1000.0) as u16);
    }
    controls
}

/// Music that somebody listens to before the glue and behind it.
struct Glued(Performer);

impl Glued {
    const TAPS: [Tap; 2] = [Tap::Unglued, Tap::Mix];

    fn new(controls: Controls) -> Self {
        let music = Composition::new(1, controls);
        let types = graph::types;
        Self(Performer::with_types(
            music,
            Rate::CLOCK,
            &Self::TAPS,
            types,
            quality(Rate::CLOCK),
            |_| {},
        ))
    }

    fn listen(&mut self, seconds: usize) -> [Recording; 2] {
        let mut heard = Self::TAPS.map(|_| Recording::default());
        for _ in 0..seconds * SECOND {
            self.0.render();
            for (heard, tap) in heard.iter_mut().zip(Self::TAPS) {
                heard.push(self.0.heard_at(tap));
            }
        }
        assert_eq!(self.0.take_faults(), [""; 0]);
        heard
    }

    fn reductions(&mut self, seconds: usize) -> Vec<f32> {
        reductions(&self.listen(seconds))
    }
}

/// What the glue takes away in every block, in decibels.
fn reductions([before, after]: &[Recording; 2]) -> Vec<f32> {
    let power = |sound: &Recording, block: usize| {
        let part = block * BLOCK..(block + 1) * BLOCK;
        let sides = [&sound.left, &sound.right].map(|side| &side[part.clone()]);
        let samples = sides.into_iter().flatten();
        samples.map(|s| f64::from(*s).powi(2)).sum::<f64>()
    };
    let made_up = super::MADE_UP.0;
    let blocks = 0..before.left.len() / BLOCK;
    let gains = blocks.map(|block| {
        let gain = 10.0 * (power(after, block) / power(before, block)).log10();
        (made_up - gain) as f32
    });
    gains.collect()
}

fn mean(values: &[f32]) -> f32 {
    values.iter().sum::<f32>() / values.len() as f32
}

/// The mean of every stretch of three seconds.
fn averages(values: &[f32]) -> Vec<f32> {
    values
        .windows(3 * SECOND)
        .step_by(SECOND / 10)
        .map(mean)
        .collect()
}

fn range(values: &[f32]) -> [f32; 2] {
    [f32::min, f32::max].map(|choose| values.iter().copied().reduce(choose).expect("some"))
}

/// The glue takes as much in these scenes when all levels are lower or higher.
fn check_other_levels(scenes: &[Scene]) {
    each(scenes.iter().copied(), |scene| {
        let mean_at = |times| {
            let mut glued = Glued::new(louder(scene.controls(), times));
            let _ = glued.listen(20);
            mean(&glued.reductions(60))
        };
        let usual = mean_at(1.0);
        // 12 dB down, 9 dB up as far as the sliders go, and as far as they go.
        let others = [0.5, 1.68, 1000.0].map(mean_at);
        println!("{scene:?}: {usual:.2} dB, {others:.2?}");
        for reduction in [&[usual], &others[..]].concat() {
            assert!((1.5..3.0).contains(&reduction), "{scene:?}: {reduction}");
        }
        for other in &others[..2] {
            assert!((other - usual).abs() < 0.3, "{scene:?}: {other}, {usual}");
        }
    });
}

#[test]
fn glue_takes_as_much_however_loud_the_music_is() {
    // One with much bass, and one with a beat.
    check_other_levels(&[Scene::Deep, Scene::Pulse]);
}

#[test]
#[ignore = "computes 32 minutes of music, for when the glue changes"]
fn glue_takes_as_much_however_loud_every_scene_is() {
    check_other_levels(&Scene::ALL);
}

#[test]
fn glue_works_in_every_scene_without_a_flutter_and_keeps_its_loudness() {
    each(Scene::ALL, |scene| {
        let mut glued = Glued::new(scene.controls());
        let _ = glued.listen(20);
        let heard = glued.listen(60);
        let reductions = reductions(&heard);
        let reduction = mean(&reductions);
        let flutter = [2.0..8.0, 4.0..16.0].map(|hertz| swing(&reductions, SECOND, hertz));
        let [before, after] = heard.map(|heard| heard.loudness());
        let louder = after - before;
        println!("{scene:?}: {reduction:.2} dB, {louder:+.2} LU, swings by {flutter:.3?} dB");
        assert!((1.5..3.0).contains(&reduction), "{scene:?}: {reduction}");
        assert!(louder.abs() < 1.0, "{scene:?}: {louder}");
        assert!(flutter.iter().all(|by| *by < 0.3), "{scene:?}: {flutter:?}");
    });
}

/// Turning an element down in its scene hardly changes what the glue does to the others.
fn check_sliders(cases: impl IntoIterator<Item = (Scene, Element)>) {
    let all = std::sync::Mutex::new(Vec::new());
    each(cases, |(scene, element)| {
        let play = |is_turned_down| {
            let mut glued = Glued::new(scene.controls());
            let _ = glued.listen(30);
            if is_turned_down {
                // The composer still counts it as switched on, so all notes stay the same.
                let range = fixed(1);
                let off = ControlChange::Level { element, range };
                glued.0.apply(off).expect("a valid change");
            }
            glued.reductions(30)
        };
        let [with, without] = [false, true].map(play);
        let rise: Vec<_> = with.iter().zip(without).map(|(a, b)| a - b).collect();
        let rise = averages(&rise);
        let [least, most] = range(&rise);
        println!("{scene:?} without {element:?}: {least:+.2} to {most:+.2} dB");
        assert!(least > -2.0 && most < 2.0, "{scene:?}, {element:?}");
        all.lock().expect("no panic").extend(rise);
    });
    let all = all.into_inner().expect("no panic");
    let within = all.iter().filter(|rise| rise.abs() <= 1.0).count();
    let share = within as f32 / all.len() as f32;
    println!("within 1 dB: {share:.3} of the time");
    assert!(share > 0.95, "{share}");
}

#[test]
fn a_slider_hardly_moves_the_other_elements() {
    // Those that are most of their scene.
    check_sliders([
        (Scene::Deep, Element::Bass),
        (Scene::Pulse, Element::Percussion),
        (Scene::Still, Element::Pads),
    ]);
}

#[test]
#[ignore = "computes an hour of music or more, for when the glue changes"]
fn no_slider_moves_the_other_elements_in_any_scene() {
    check_sliders(Scene::ALL.into_iter().flat_map(|scene| {
        let is_on = move |element: &Element| scene.controls().levels[*element].is_on();
        let elements = Element::ALL.into_iter().filter(is_on);
        elements.map(move |element| (scene, element))
    }));
}

#[test]
fn elements_that_are_switched_on_are_reduced_as_usual_at_once() {
    each([Scene::Everyday, Scene::Deep], |scene| {
        let mut controls = scene.controls();
        let levels = controls.levels;
        for (element, range) in controls.levels.iter_mut() {
            if element != Element::Noise {
                *range = fixed(0);
            }
        }
        let mut glued = Glued::new(controls);
        let _ = glued.listen(40);
        for element in Element::ALL {
            let range = levels[element];
            let on = ControlChange::Level { element, range };
            glued.0.apply(on).expect("a valid change");
        }
        let heard = glued.reductions(80);
        let usual = mean(&heard[30 * SECOND..]);
        let [least, most] = range(&averages(&heard[..20 * SECOND])).map(|r| r - usual);
        println!("{scene:?}: {usual:.2} dB, at first {least:+.2} to {most:+.2}");
        assert!(least > -1.3 && most < 1.3, "{scene:?}: {least:+} {most:+}");
    });
}

#[test]
fn bass_does_not_conduct_the_glue() {
    /// A steady chord, and twice a second a stroke of the bass that is twice as strong.
    fn sound(element: Element, time: f64) -> [f64; 2] {
        [match element {
            Element::Pads => 0.05 * (TAU * 750.0 * time).sin(),
            Element::Bass => {
                let stroke = 0.1 * (0.5 - 0.5 * (TAU * 2.0 * time).cos()).powi(2);
                stroke * (TAU * 45.0 * time).sin()
            }
            _ => 0.0,
        }; 2]
    }
    each(RATES, |hertz| {
        let taps = Glued::TAPS;
        let rate = Rate::new(hertz).expect("a rate in the range");
        let elements = [Element::Pads, Element::Bass];
        // A steady tone comes and goes in a room, and the glue follows that rightly.
        let controls = Controls {
            reverb: fixed(0).high(),
            echo: fixed(0).high(),
            ..only(&elements.map(|element| (element, 700)))
        };
        let events = elements.map(instrument).to_vec();
        let mut stage = Stage::new(rate, controls, events, &taps, playing(sound));
        let _ = stage.listen(25.0, taps);
        let reductions = reductions(&stage.listen(5.0, taps));
        let [least, most] = range(&reductions);
        println!("{hertz} Hz: {least:.2} to {most:.2} dB");
        assert!(most - least < 0.2, "{hertz} Hz: {least} {most}");
    });
}

/// Plays a sound of one element that nothing else is done to, and listens before the master and
/// behind it. The sliders of the others are where the second number says, but these are silent.
fn through_the_master(
    hertz: u32,
    others: u16,
    sound: fn(Element, f64) -> [f64; 2],
) -> [Recording; 2] {
    // The drums have hardly an equalizer.
    const ELEMENT: Element = Element::Percussion;
    let taps = [Tap::Mix, Tap::Out];
    let rate = Rate::new(hertz).expect("a rate in the range");
    let mut controls = only(&Element::ALL.map(|element| (element, others)));
    controls.levels[ELEMENT] = fixed(1000);
    let events = vec![instrument(ELEMENT)];
    let mut stage = Stage::new(rate, controls, events, &taps, playing(sound));
    let _ = stage.listen(8.0, taps);
    stage.listen(1.0, taps)
}

#[test]
fn master_makes_room_first_then_doubles_and_adds_almost_nothing() {
    for (hertz, others) in at_rates([0, 1000]) {
        let [before, after] = through_the_master(hertz, others, |_, time| {
            [0.25 * (TAU * 300.0 * time).sin(); 2]
        });
        let mut levels = only(&Element::ALL.map(|element| (element, others))).levels;
        levels[Element::Percussion] = fixed(1000);
        let room = room(&levels);
        let level = |heard: &Recording, of: f64| {
            level_at(&heard.left, of * f64::from(SAMPLE_RATE) / f64::from(hertz))
        };
        let gain = level(&after, 300.0) - level(&before, 300.0);
        let third = level(&after, 900.0) - level(&after, 300.0);
        println!("{hertz} Hz, {others}: {gain:.2} dB, third harmonic {third:.1} dB, room {room}");
        let doubled = 20.0 * (2.0 * f64::from(room)).log10();
        assert!((gain - doubled).abs() < 0.1, "{hertz} Hz: {gain} {doubled}");
        // With the curve of the engine it is x - 0.037 x³.
        let expected = 20.0 * (0.037 * (room * before.peak()).powi(2) / 4.0).log10();
        // The profile of the page bends a little less.
        let bent = third - f64::from(expected);
        assert!((-3.5..1.5).contains(&bent), "{third} {expected}");
    }
}

#[test]
fn master_catches_overload() {
    for hertz in RATES {
        let [before, after] = through_the_master(hertz, 0, |_, time| {
            // Tones that share no period.
            let tones = [200.0, 331.7, 1_234.5, 2_345.6].map(|of| (TAU * of * time).sin());
            [tones.iter().sum(); 2]
        });
        assert!(before.peak() > 2.0);
        assert!((0.8..0.9).contains(&after.peak()), "{}", after.peak());
    }
}

#[test]
fn stems_have_the_gain_of_the_glue() {
    let buses = [
        BusId::Element(Element::Pads),
        BusId::Element(Element::Noise),
    ];
    let taps = [Tap::Unglued, Tap::Mix];
    let more = buses.map(|id| [Tap::Bus(id), Tap::Stem(id)]);
    let all: Vec<_> = taps.into_iter().chain(more.into_iter().flatten()).collect();
    let music = Composition::new(1, Scene::Pulse.controls());
    let mut performer = Performer::with_types(
        music,
        Rate::CLOCK,
        &all,
        graph::types,
        quality(Rate::CLOCK),
        |_| {},
    );
    let mut heard = all.iter().map(|_| Recording::default()).collect::<Vec<_>>();
    for _ in 0..40 * SECOND {
        performer.render();
        for (heard, tap) in heard.iter_mut().zip(&all) {
            heard.push(performer.heard_at(*tap));
        }
    }
    let gains = |pair: usize| {
        let [before, after] = [0, 1].map(|i| &heard[2 * pair + i].left);
        let blocks = before
            .chunks(BLOCK)
            .zip(after.chunks(BLOCK))
            .skip(20 * SECOND);
        let gain = blocks.map(|(before, after)| {
            let power = |part: &[f32]| part.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>();
            10.0 * (power(after) / power(before)).log10()
        });
        gain.collect::<Vec<_>>()
    };
    let mix = gains(0);
    let moves =
        mix.iter().copied().fold(f64::MIN, f64::max) - mix.iter().copied().fold(f64::MAX, f64::min);
    assert!(moves > 0.5, "{moves}");
    for pair in [1, 2] {
        for (gain, expected) in gains(pair).iter().zip(&mix) {
            assert!((gain - expected).abs() < 0.1, "{gain} {expected}");
        }
    }
}
