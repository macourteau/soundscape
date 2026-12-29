//! What is heard of the mixer: the graph with sounds that show what becomes of them.

use std::f64::consts::TAU;

use soundscape_engine::{
    audio::{Rate, SAMPLE_RATE},
    element::Element,
    event::{Event, Note, NoteId, TimedEvent, Velocity},
    harmony::Pitch,
    instruments::InstrumentSet,
    mixer::BusId,
    scenes::{Controls, Scene},
    test_sound::{Recording, each, level_at, peak, spectrum},
    time::SampleTime,
};

use crate::{
    graph::{self, Tap},
    stage::{Stage, fixed, instrument, playing},
};

/// Rates that differ in all that matters: the lowest, a common one that is not that of the clock, the
/// clock's and the highest.
const RATES: [u32; 4] = [8_000, 44_100, 48_000, 192_000];

/// The low cut of an element, in hertz, and the lowest tone that the composer and its instruments
/// make, if it has tones. Both are those without a bass, whose range the drone then takes over.
const LOWS: [(Element, f64, Option<f64>); 8] = [
    (Element::Noise, 20.0, None),
    (Element::TunedNoise, 55.0, Some(110.0)),
    (Element::Drone, 32.0, Some(65.4)),
    (Element::Pads, 70.0, Some(146.8)),
    (Element::Bass, 20.0, Some(49.0)),
    (Element::Bells, 95.0, Some(196.0)),
    (Element::Leads, 130.0, Some(261.6)),
    (Element::Percussion, 20.0, Some(55.0)),
];

fn rate(hertz: u32) -> Rate {
    Rate::new(hertz).expect("a rate in the range")
}

/// Controls with these elements at a level, and all others switched off.
fn only(levels: &[(Element, u16)]) -> Controls {
    let mut controls = Scene::Everyday.controls();
    for element in Element::ALL {
        let level = levels.iter().find(|(other, _)| *other == element);
        controls.levels[element] = fixed(level.map_or(0, |(_, level)| *level));
    }
    controls
}

/// A stage on which every element plays a sound for as long as it lasts.
fn sounding(
    hertz: u32,
    controls: Controls,
    taps: &[Tap],
    sound: fn(Element, f64) -> [f64; 2],
) -> Stage {
    let events = Element::ALL.map(instrument).into();
    Stage::new(rate(hertz), controls, events, taps, playing(sound))
}

fn sine(hertz: f64, time: f64) -> f64 {
    (TAU * hertz * time).sin()
}

/// The level of a tone in decibels at any rate.
fn tone(heard: &Recording, hertz: f64, rate: u32) -> f64 {
    level_at(
        &heard.left,
        hertz * f64::from(SAMPLE_RATE) / f64::from(rate),
    )
}

#[test]
fn every_element_has_a_low_cut_below_its_lowest_tone() {
    /// The tones that show the cut, so quiet that nobody makes room for them.
    fn tones(element: Element, time: f64) -> [f64; 2] {
        let (_, cut, lowest) = LOWS[element as usize];
        let tones = [Some(cut), Some(cut / 4.0), lowest];
        let tones = tones.into_iter().flatten();
        [tones.map(|hertz| 1e-3 * sine(hertz, time)).sum(); 2]
    }
    let cases = RATES
        .iter()
        .flat_map(|&hertz| LOWS.map(|case| (hertz, case)));
    each(cases, |(hertz, (element, cut, lowest))| {
        let taps = [Tap::Tracks(element), Tap::Stem(BusId::Element(element))];
        let mut stage = sounding(hertz, only(&[(element, 1000)]), &taps, tones);
        // The cut has to settle.
        stage.listen(1.0, taps);
        let [before, after] = stage.listen(4.0, taps);
        let gain = |at| tone(&after, at, hertz) - tone(&before, at, hertz);
        let what = format!("{element:?} at {hertz} Hz");
        assert!((gain(cut) + 3.0).abs() < 0.1, "{what}: {}", gain(cut));
        assert!(gain(cut / 4.0) < -23.0, "{what}: {}", gain(cut / 4.0));
        if let Some(lowest) = lowest {
            // The bands that move reach down to it with a few tenths of a decibel.
            assert!(gain(lowest) > -0.8, "{what}: {}", gain(lowest));
        }
    });
}

#[test]
fn drone_leaves_the_lowest_range_to_a_bass_without_a_click() {
    /// The lowest tone of a drone without a bass, the lowest beside one, and the one above.
    const TONES: [f64; 3] = [65.4, 130.8, 261.6];
    for hertz in RATES {
        let drone = [Tap::Stem(BusId::Element(Element::Drone))];
        let mut stage = sounding(hertz, only(&[(Element::Drone, 1000)]), &drone, |_, time| {
            [TONES.map(|hertz| 0.1 * sine(hertz, time)).iter().sum(); 2]
        });
        stage.listen(1.0, drone);
        let [alone] = stage.listen(2.0, drone);
        // As for the composer, it does not matter how loud the bass is.
        stage.controls.levels[Element::Bass] = fixed(1);
        // The cut takes 10 seconds to move.
        let [moving] = stage.listen(12.0, drone);
        let [beside] = stage.listen(2.0, drone);
        let taken = TONES.map(|at| tone(&alone, at, hertz) - tone(&beside, at, hertz));
        println!("{hertz} Hz: taken from {TONES:?} Hz: {taken:.2?} dB");
        assert!(taken[0] > 15.0, "the lowest tone is gone: {taken:?}");
        assert!(taken[1] > 6.0, "the next gives way: {taken:?}");
        assert!(taken[2] < 2.0, "the one above them stays: {taken:?}");

        // Clicks reach far above the tones. A step of a hundredth in all of them has -66 dB there.
        let parts = moving.left.as_chunks::<4096>().0.iter();
        let shares = parts.map(|part| {
            let power = spectrum(part);
            let first = 2_000 * part.len() / hertz as usize;
            power[first..].iter().sum::<f64>() / power.iter().sum::<f64>()
        });
        let clicks = 10.0 * shares.fold(0.0, f64::max).log10();
        assert!(clicks < -80.0, "{hertz} Hz: {clicks:.1} dB above 2 kHz");
    }
}

#[test]
fn nothing_makes_room_for_a_sound_that_is_turned_down() {
    let pads = [Tap::Stem(BusId::Element(Element::Pads))];
    for hertz in RATES {
        let [silent, muted, heard] = [None, Some(0), Some(700)].map(|level| {
            let controls = only(&[(Element::Pads, 700), (Element::Leads, level.unwrap_or(700))]);
            let mut stage = if level.is_some() {
                sounding(hertz, controls, &pads, |_, time| {
                    [0.1 * sine(700.0, time); 2]
                })
            } else {
                sounding(hertz, controls, &pads, |element, time| {
                    let is_silent = element == Element::Leads;
                    [if is_silent {
                        0.0
                    } else {
                        0.1 * sine(700.0, time)
                    }; 2]
                })
            };
            stage.listen(3.0, pads);
            let [pads] = stage.listen(1.0, pads);
            pads
        });
        assert!(peak(&silent.left) > 0.01);
        assert!(silent == muted, "{hertz} Hz: a lead that nobody hears");
        let yielded = tone(&silent, 700.0, hertz) - tone(&heard, 700.0, hertz);
        assert!((2.0..3.1).contains(&yielded), "{hertz} Hz: {yielded} dB");
    }
}

#[test]
fn no_track_rumbles_below_its_low_cut() {
    /// Seconds for which a note is held, and in which it rings after that.
    const HELD: u64 = 2;
    // The lows of the others are meant to be heard.
    let cases = LOWS.into_iter().filter(|(element, ..)| {
        !matches!(
            element,
            Element::Noise | Element::Bass | Element::Percussion
        )
    });
    let cases = cases.flat_map(|(element, cut, _)| {
        let instruments = InstrumentSet::all_for(element).iter();
        instruments.map(move |instrument| (element, instrument, cut))
    });
    each(cases, |(element, instrument, cut)| {
        let at = |seconds: u64, event| TimedEvent {
            time: SampleTime(seconds * u64::from(SAMPLE_RATE)),
            event,
        };
        let start = Event::Instrument {
            element,
            instrument,
            gradual: false,
        };
        // The composer leaves the range of the held notes to them.
        let lowest = match element {
            Element::Bells => 67,
            Element::Leads => 60,
            _ => 50,
        };
        let notes = [0, 7, 12, 17].into_iter().zip(0..);
        let notes = notes.flat_map(|(above, number)| {
            let id = NoteId(number);
            let note = Event::NoteOn(Note {
                id,
                element,
                pitch: Pitch(lowest + above),
                velocity: Velocity(100),
            });
            let begins = 2 * HELD * u64::from(number);
            [
                at(begins, note),
                at(begins + HELD, Event::NoteOff { element, id }),
            ]
        });
        let events = [at(0, start)].into_iter().chain(notes).collect();
        let stem = [Tap::Stem(BusId::Element(element))];
        let controls = only(&[(element, 1000)]);
        let mut stage = Stage::new(Rate::CLOCK, controls, events, &stem, graph::types);
        let [heard] = stage.listen(16.0, stem);
        let below = heard.share(1.0, cut);
        println!("{instrument:?}: {below:.1} dB below {cut} Hz");
        // The loudest is the hammer of Felt upright, whose knock is meant to be heard.
        assert!(below < -29.0, "{instrument:?}: {below} dB");
    });
}
