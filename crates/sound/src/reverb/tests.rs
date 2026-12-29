use std::f64::consts::TAU;

use soundscape_engine::{
    audio::{Rate, SAMPLE_RATE},
    echo::ShortEcho,
    element::Element,
    event::{Event, Note, NoteId, TimedEvent, Velocity},
    harmony::Pitch,
    mixer::BusId,
    scenes::Controls,
    test_sound::{Recording, each, level_at},
    time::SampleTime,
};

use crate::{
    graph::Tap,
    stage::{RATES, Stage, fixed, instrument, only, playing},
};

const REVERB: Tap = Tap::Bus(BusId::Reverb);
/// One whose equalizer is only a low cut.
const ELEMENT: Element = Element::Bells;

/// A stage with one element, whose sound lasts as long as it says itself. The room is as loud as it
/// can be, and so is a steady echo.
fn stage(hertz: u32, echo: u16, taps: &[Tap], sound: fn(Element, f64) -> [f64; 2]) -> Stage {
    let rate = Rate::new(hertz).expect("a rate in the range");
    let controls = Controls {
        reverb: fixed(1000).high(),
        echo: fixed(echo).high(),
        ..only(&[(ELEMENT, 1000)])
    };
    let echo = TimedEvent {
        time: SampleTime(0),
        event: Event::ShortEcho(ShortEcho::Steady),
    };
    // A note opens the way to the echoes. It makes no other sound.
    let note = TimedEvent {
        time: SampleTime(0),
        event: Event::NoteOn(Note {
            id: NoteId(1),
            element: ELEMENT,
            pitch: Pitch(69),
            velocity: Velocity(100),
        }),
    };
    let events = vec![instrument(ELEMENT), echo, note];
    Stage::new(rate, controls, events, taps, playing(sound))
}

fn tones(hertz: &[f64], time: f64) -> [f64; 2] {
    [hertz.iter().map(|of| 0.1 * (TAU * of * time).sin()).sum(); 2]
}

/// The level of a tone on both sides in decibels, at any rate.
fn tone(heard: &Recording, hertz: f64, rate: u32) -> f64 {
    let at = hertz * f64::from(SAMPLE_RATE) / f64::from(rate);
    let power = [&heard.left, &heard.right].map(|side| 10_f64.powf(level_at(side, at) / 10.0));
    10.0 * (f64::midpoint(power[0], power[1])).log10()
}

#[test]
fn room_is_dark_and_has_no_deep_bass() {
    each(RATES, |hertz| {
        // Several tones each, because a room favours some.
        const PARTS: [[f64; 4]; 3] = [
            [44.0, 47.0, 51.0, 55.0],
            [710.0, 830.0, 970.0, 1_130.0],
            [3_000.0, 3_170.0, 3_310.0, 3_490.0],
        ];
        let taps = [Tap::Tracks(ELEMENT), REVERB];
        let mut stage = stage(hertz, 0, &taps, |_, time| tones(&PARTS.concat(), time));
        let _ = stage.listen(12.0, taps);
        let [before, after] = stage.listen(20.0, taps);
        let [deep, middle, high] = PARTS.map(|part| {
            let gains = part.map(|of| tone(&after, of, hertz) - tone(&before, of, hertz));
            gains.iter().sum::<f64>() / 4.0
        });
        println!("{hertz} Hz: {deep:.1} dB deep, {middle:.1} dB in the middle, {high:.1} dB high");
        assert!(deep < middle - 20.0, "{deep} {middle}");
        assert!(high < middle - 3.0, "{high} {middle}");
    });
}

#[test]
fn middle_rings_twice_as_long_as_the_highs() {
    const MIDDLE: [f64; 6] = [610.0, 660.0, 700.0, 750.0, 810.0, 880.0];
    const HIGH: [f64; 6] = [3_100.0, 3_180.0, 3_250.0, 3_330.0, 3_410.0, 3_480.0];
    /// A stroke of two seconds.
    fn stroke(_: Element, time: f64) -> [f64; 2] {
        if time < 2.0 {
            tones(&[MIDDLE, HIGH].concat(), time)
        } else {
            [0.0; 2]
        }
    }
    each(RATES, |hertz| {
        let mut stage = stage(hertz, 0, &[REVERB], stroke);
        let _ = stage.listen(2.5, [REVERB]);
        let [first, second, _, fourth] = [(); 4].map(|()| {
            let [heard] = stage.listen(1.0, [REVERB]);
            [MIDDLE, HIGH].map(|tones| {
                let powers = tones.map(|of| 10_f64.powf(tone(&heard, of, hertz) / 10.0));
                10.0 * powers.iter().sum::<f64>().log10()
            })
        });
        let middle = 60.0 * 3.0 / (first[0] - fourth[0]);
        let high = 60.0 / (first[1] - second[1]);
        // The engine has 6 and 3 seconds. The bands blend, so neither has the time of its setting.
        println!("{hertz} Hz: {middle:.1} s in the middle, {high:.1} s high");
        assert!((5.0..8.0).contains(&middle), "{hertz} Hz: {middle}");
        assert!((2.4..3.6).contains(&high), "{hertz} Hz: {high}");
    });
}

#[test]
fn an_echo_sounds_in_the_same_room_as_its_note() {
    /// A stroke of a tenth of a second.
    fn stroke(_: Element, time: f64) -> [f64; 2] {
        if time < 0.1 {
            tones(&[700.0], 3.0 * time)
        } else {
            [0.0; 2]
        }
    }
    each(RATES, |hertz| {
        // Once the reverb of the note has faded for some seconds.
        let [without, with] = [0, 1000].map(|echo| {
            let mut stage = stage(hertz, echo, &[REVERB], stroke);
            let _ = stage.listen(3.0, [REVERB]);
            stage.listen(1.0, [REVERB])[0].peak()
        });
        println!("{hertz} Hz: {without} without an echo, {with} with it");
        assert!(with > 1.2 * without, "{hertz} Hz: {with} {without}");
    });
}
