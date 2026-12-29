mod notes;

use std::f64::consts::TAU;

use soundscape_engine::{
    Transport,
    audio::{Rate, SAMPLE_RATE},
    echo::LongEcho,
    element::Element,
    event::{Event, Note, NoteId, TimedEvent, Velocity},
    harmony::Pitch,
    instruments::InstrumentId,
    scenes::Controls,
    test_sound::{Recording, each, level_at, peak, steepest_step},
    time::SampleTime,
};

use super::*;
use crate::{
    graph::Tap,
    stage::{RATES, Stage, at_rates, fixed, instrument, only, playing, striking},
};

const ELEMENT: Element = Element::Bells;
const DRY: Tap = Tap::Bus(BusId::Element(ELEMENT));
const SHORT: [(ShortEcho, Tap); 2] = [
    (ShortEcho::Steady, Tap::Bus(BusId::Echo)),
    (ShortEcho::PingPong, Tap::Bus(BusId::PingPongEcho)),
];
const LONG: Tap = Tap::Bus(BusId::LongEcho);

/// Tones, about.
const TONES: [f64; 4] = [400.0, 800.0, 1_200.0, 2_000.0];

/// An event some seconds after the start.
fn at(seconds: f64, event: Event) -> TimedEvent {
    let time = SampleTime((seconds * f64::from(SAMPLE_RATE)).round() as u64);
    TimedEvent { time, event }
}

fn strike(element: Element, id: u32, key: u8) -> Event {
    Event::NoteOn(Note {
        id: NoteId(id),
        element,
        pitch: Pitch(key),
        velocity: Velocity(100),
    })
}

/// Opens the long echo.
fn opens(seconds: u32, count: u8) -> Event {
    let delay = seconds * SAMPLE_RATE;
    Event::LongEcho(LongEcho::Opens {
        element: ELEMENT,
        repeats: Repeats { delay, count },
    })
}

fn rate(hertz: u32) -> Rate {
    Rate::new(hertz).expect("a rate in the range")
}

/// Controls with one element at its full level and with loud echoes.
fn controls(element: Element, bpm: u32) -> Controls {
    Controls {
        tempo: Tempo::from_bpm(bpm),
        echo: fixed(1000).high(),
        ..only(&[(element, 1000)])
    }
}

/// The level of a tone at any rate, in decibels: at the left, at the right and in mono.
fn tone(heard: &Recording, hertz: f64, rate: u32) -> [f64; 3] {
    let at = hertz * f64::from(SAMPLE_RATE) / f64::from(rate);
    [&heard.left, &heard.right, &heard.mono().left].map(|side| level_at(side, at))
}

/// The part between two moments, in seconds.
fn between(heard: &Recording, start: f64, end: f64, rate: u32) -> Recording {
    let [start, end] = [start, end].map(|time| (time * f64::from(rate)).round() as usize);
    heard.samples(start..end)
}

/// Adds a sound to another one.
fn add(sum: &mut Recording, other: &Recording) {
    for (sum, other) in [(&mut sum.left, &other.left), (&mut sum.right, &other.right)] {
        sum.iter_mut()
            .zip(other)
            .for_each(|(sum, other)| *sum += other);
    }
}

/// A stroke of three tenths of a second.
fn stroke(_: u8, time: f64) -> [f64; 2] {
    let level = if time < 0.3 { 0.2 } else { 0.0 };
    let tones = [400.0, 3_000.0].map(|hertz| (TAU * hertz * time).sin());
    [level * tones.iter().sum::<f64>(); 2]
}

/// A tone that does not end.
fn hum(_: u8, time: f64) -> [f64; 2] {
    [0.2 * (TAU * 400.0 * time).sin(); 2]
}

/// Notes begin a second after the start.
const FIRST: f64 = 1.0;

/// Plays one note a second after the start, which a short and the long echo repeat. Listens from there
/// on.
fn one_note<const COUNT: usize>(
    hertz: u32,
    bpm: u32,
    echo: ShortEcho,
    sound: impl Fn(u8, f64) -> [f64; 2] + Copy + Send + Sync + 'static,
    seconds: f64,
    taps: [Tap; COUNT],
) -> [Recording; COUNT] {
    let events = vec![
        instrument(ELEMENT),
        at(0.0, Event::ShortEcho(echo)),
        at(FIRST, opens(2, 3)),
        at(FIRST, strike(ELEMENT, 1, 69)),
    ];
    let controls = controls(ELEMENT, bpm);
    let mut stage = Stage::new(rate(hertz), controls, events, &taps, striking(sound));
    let before = stage.listen(FIRST, taps);
    assert!(before.iter().all(|heard| heard.peak() <= 0.0));
    stage.listen(seconds, taps)
}

#[test]
fn repeats_come_on_time_and_each_is_quieter_and_darker() {
    // One beat is as long as the echo can be at the slowest tempo.
    let cases = [30, 60]
        .into_iter()
        .flat_map(|bpm| SHORT.map(|echo| (bpm, echo)));
    each(at_rates(cases), |(hertz, (bpm, (echo, tap)))| {
        let interval = echo.interval().beats() * 60.0 / f64::from(bpm);
        let [heard] = one_note(hertz, bpm, echo, stroke, 3.5 * interval, [tap]);
        let what = format!("{echo:?} at {bpm} a minute and {hertz} Hz");
        let first = between(&heard, 0.0, interval - 0.002, hertz);
        assert!(first.peak() < 1e-4, "{what}: {}", first.peak());
        let repeats = [1.0, 2.0, 3.0].map(|number| {
            let start = number * interval;
            let heard = between(&heard, start, start + 0.3, hertz);
            [400.0, 3_000.0].map(|of| tone(&heard, of, hertz)[2])
        });
        println!("{what}: {repeats:.1?}");
        assert!(repeats[0][0] > repeats[0][1] + 6.0, "{what}: {repeats:.1?}");
        for pair in repeats.windows(2) {
            let [low, high] = [0, 1].map(|of| pair[0][of] - pair[1][of]);
            assert!((6.5..7.6).contains(&low), "{what}: {repeats:.1?}");
            assert!(high > low + 6.0, "{what}: {repeats:.1?}");
        }
    });
}

#[test]
fn repeats_add_to_a_tone_that_still_sounds() {
    let short = SHORT
        .into_iter()
        .flat_map(|case| [46, 60, 76, 120].map(|bpm| (bpm, case)));
    // The long echo does not follow the tempo.
    let cases = short.chain([(60, (ShortEcho::Steady, LONG))]);
    each(at_rates(cases), |(hertz, (bpm, (echo, tap)))| {
        let interval = if tap == LONG {
            2.0
        } else {
            echo.interval().beats() * 60.0 / f64::from(bpm)
        };
        // Those next to them that make whole cycles from one repeat to the next.
        let tones = TONES.map(|hertz| (hertz * interval).round() / interval);
        let sound = move |_: u8, time: f64| {
            let tones = tones.map(|hertz| 0.05 * (TAU * hertz * time).sin());
            [tones.iter().sum(); 2]
        };
        let [mut both, wet] = one_note(hertz, bpm, echo, sound, 4.0 * interval, [DRY, tap]);
        add(&mut both, &wet);
        // Repeats come at whole samples. At 8 kHz a high tone can be off by an eighth of a cycle.
        let [first, later] = if hertz == 8_000 {
            [1.5, -0.7]
        } else {
            [2.5, -0.5]
        };
        for of in tones {
            // With no repeat, with one and so on.
            let levels = [0.0, 1.0, 2.0, 3.0].map(|number| {
                let start = (number + 0.2) * interval;
                let heard = between(&both, start, start + 0.7 * interval, hertz);
                tone(&heard, of, hertz)
            });
            let what = format!("{echo:?}, {tap:?} at {bpm} a minute and {hertz} Hz, {of} Hz");
            let steps =
                |before: usize| [0, 1, 2].map(|i| levels[before + 1][i] - levels[before][i]);
            assert!(
                steps(0).iter().all(|&step| step > first),
                "{what}: {levels:.1?}"
            );
            for before in [1, 2] {
                let holds = steps(before).iter().all(|&step| step > later);
                assert!(holds, "{what}: {levels:.1?}");
            }
        }
    });
}

#[test]
fn repeats_keep_their_pitch_while_the_tempo_glides() {
    let glides = [(60, 76), (60, 120), (120, 60), (40, 60)];
    let cases = glides
        .into_iter()
        .flat_map(|glide| SHORT.map(|echo| (glide, echo)));
    each(at_rates(cases), |(hertz, ((from, to), (echo, tap)))| {
        let events = vec![
            instrument(ELEMENT),
            at(0.0, Event::ShortEcho(echo)),
            at(0.0, strike(ELEMENT, 1, 69)),
        ];
        let controls = controls(ELEMENT, from);
        let mut stage = Stage::new(rate(hertz), controls, events, &[tap], striking(hum));
        let [before] = stage.listen(12.0, [tap]);
        let usual = before.peak();
        stage.controls.tempo = Tempo::from_bpm(to);
        let [moving] = stage.listen(20.0, [tap]);
        let what = format!("{echo:?} from {from} to {to} at {hertz} Hz");
        assert!(moving.peak() < 1.3 * usual, "{what}: {}", moving.peak());
        // Two times in turn can cancel each other, but the level has to go there slowly. It would
        // flutter otherwise.
        let levels = (0..400).map(|part| {
            let start = f64::from(part) * 0.05;
            let heard = between(&moving, start, start + 0.05, hertz);
            10_f64.powf(tone(&heard, 400.0, hertz)[0] / 20.0)
        });
        let levels: Vec<_> = levels.collect();
        let leaps = levels.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        let leap = leaps.fold(0.0, f64::max) / f64::from(usual);
        println!("{what}: within 50 ms, the level moves by up to {leap:.2} of itself");
        assert!(leap < 0.3, "{what}: {leap}");
        for second in 0..20 {
            let start = f64::from(second);
            let heard = between(&moving, start, start + 1.0, hertz);
            // A semitone is 24 Hz. While one time fades into another, the level can dip.
            let loudest = (378..=424).step_by(2).map(f64::from).max_by(|&a, &b| {
                let [a, b] = [a, b].map(|of| tone(&heard, of, hertz)[0]);
                a.total_cmp(&b)
            });
            let loudest = loudest.expect("some tones");
            assert!(
                (398.0..=402.0).contains(&loudest),
                "{what}, second {second}: {loudest} Hz"
            );
        }
    });
}

#[test]
fn repeats_are_on_time_after_the_tempo_has_glided() {
    const LATER: f64 = 40.0;
    let cases = [(60, 76), (76, 60)]
        .into_iter()
        .flat_map(|glide| SHORT.map(|echo| (glide, echo)));
    each(at_rates(cases), |(hertz, ((from, to), (echo, tap)))| {
        let events = vec![
            instrument(ELEMENT),
            at(0.0, Event::ShortEcho(echo)),
            at(LATER, strike(ELEMENT, 1, 69)),
        ];
        let controls = controls(ELEMENT, from);
        let mut stage = Stage::new(rate(hertz), controls, events, &[tap], striking(stroke));
        stage.controls.tempo = Tempo::from_bpm(to);
        let _ = stage.listen(LATER, [tap]);
        let interval = echo.interval().beats() * 60.0 / f64::from(to);
        let [heard] = stage.listen(interval + 0.3, [tap]);
        let [before, after] = [(0.0, interval - 0.002), (interval, interval + 0.02)]
            .map(|(start, end)| between(&heard, start, end, hertz).peak());
        let what = format!("{echo:?} from {from} to {to} at {hertz} Hz");
        assert!(before < 1e-4 && after > 0.01, "{what}: {before} {after}");
    });
}

#[test]
fn level_of_an_element_goes_for_what_it_sends_as_well() {
    let reverb = Tap::Bus(BusId::Reverb);
    let cases = [
        SHORT[0],
        SHORT[1],
        (ShortEcho::Steady, LONG),
        (ShortEcho::Steady, reverb),
    ];
    each(at_rates(cases), |(hertz, (echo, tap))| {
        let events = || {
            let phrase = (tap == LONG).then(|| at(0.0, opens(1, 3)));
            let first = [instrument(ELEMENT), at(0.0, Event::ShortEcho(echo))];
            let events = first.into_iter().chain(phrase);
            let events = events.chain([at(0.0, strike(ELEMENT, 1, 69))]);
            events.collect::<Vec<_>>()
        };
        let taps = [DRY, tap];
        let stage = |level| {
            let controls = Controls {
                levels: only(&[(ELEMENT, level)]).levels,
                ..controls(ELEMENT, 60)
            };
            Stage::new(rate(hertz), controls, events(), &taps, striking(hum))
        };
        let [half, full] = [500, 1000].map(|level| {
            let mut stage = stage(level);
            let _ = stage.listen(4.0, taps);
            (stage.listen(2.0, taps).map(|heard| heard.peak()), stage)
        });
        for (half, full) in half.0.iter().zip(full.0) {
            assert!((full / half - 4.0).abs() < 0.1, "{tap:?}: {half} {full}");
        }

        // Turned down, only its echo is left, and that fades as well.
        let mut stage = full.1;
        stage.controls.levels[ELEMENT] = fixed(0);
        let _ = stage.listen(2.0, taps);
        let [dry, wet] = stage.listen(1.0, taps);
        assert!(dry.peak() <= 0.0 && wet.peak() > 1e-4, "{tap:?}");
        let _ = stage.listen(17.0, taps);
        let [_, wet] = stage.listen(1.0, taps);
        assert!(wet.peak() < 1e-4, "{tap:?}: {}", wet.peak());
    });
}

#[test]
fn repeats_lean_to_both_sides_in_turn_or_stay_in_place() {
    // How much louder the left side is, in decibels, for the first three repeats.
    let leans = |hertz, (echo, tap): (ShortEcho, Tap), sound: fn(u8, f64) -> _| {
        let [heard] = one_note(hertz, 60, echo, sound, 4.0, [tap]);
        [1.0, 2.0, 3.0].map(|number| {
            let start = number * echo.interval().beats();
            let heard = between(&heard, start, start + 0.3, hertz);
            let [left, right, _] = tone(&heard, 400.0, hertz);
            left - right
        })
    };
    for hertz in RATES {
        let [steady, ping_pong] = SHORT.map(|echo| leans(hertz, echo, stroke));
        assert!(steady.iter().all(|lean| lean.abs() < 0.01), "{steady:?}");
        for (lean, expected) in ping_pong.iter().zip([4.2, -4.2, 4.2]) {
            assert!((lean - expected).abs() < 0.2, "{ping_pong:?}");
        }
        let left = leans(hertz, SHORT[0], |key, time| [stroke(key, time)[0], 0.0]);
        assert!(left.iter().all(|&lean| lean > 60.0), "{left:?}");
    }
}

#[test]
fn sends_move_slowly_from_one_short_echo_to_the_other() {
    for hertz in RATES {
        let events = vec![
            instrument(ELEMENT),
            at(0.0, strike(ELEMENT, 1, 69)),
            at(21.0, Event::ShortEcho(ShortEcho::PingPong)),
        ];
        let taps = SHORT.map(|(_, tap)| tap);
        let controls = controls(ELEMENT, 60);
        let mut stage = Stage::new(rate(hertz), controls, events, &taps, striking(hum));
        let _ = stage.listen(20.0, taps);
        // The steepest that a sine of this level gets.
        let steepest = (TAU * 400.0 / f64::from(hertz)) as f32;
        let mut levels = Vec::new();
        for _ in 0..45 {
            let heard = stage.listen(1.0, taps);
            let level = heard.each_ref().map(Recording::peak);
            for (heard, level) in heard.iter().zip(level) {
                let step = steepest_step(&heard.left);
                assert!(step < 1.05 * steepest * level + 1e-6, "{hertz} Hz: {step}");
            }
            levels.push(level);
        }
        let before = levels[0][0];
        assert!(before > 0.01 && levels[0][1] <= 0.0, "{:?}", levels[0]);
        let [halfway, end] = [levels[7], levels[44]];
        assert!(
            halfway.iter().all(|&level| level > 0.2 * before),
            "{halfway:?}"
        );
        assert!(end[0] < 1e-3 * end[1] && end[1] > 0.01, "{end:?}");
    }
}

#[test]
fn hat_that_is_meant_to_echo_opens_the_sends_for_itself_only() {
    const HAT: u8 = 42;
    const ECHOING_HAT: u8 = 44;
    let echo_of = |keys: [u8; 2], (echo, tap): (ShortEcho, Tap)| {
        let element = Element::Percussion;
        let events = vec![
            instrument(element),
            at(0.0, Event::ShortEcho(echo)),
            at(FIRST, strike(element, 1, keys[0])),
            at(FIRST + 8.0, strike(element, 2, keys[1])),
        ];
        let controls = controls(element, 60);
        let mut stage = Stage::new(Rate::CLOCK, controls, events, &[tap], striking(stroke));
        // The echo of the first one has faded by then.
        let _ = stage.listen(FIRST + 8.0, [tap]);
        let [heard] = stage.listen(8.0, [tap]);
        tone(&heard, 400.0, SAMPLE_RATE)[2]
    };
    let [steady, ping_pong] = SHORT;
    let plain = echo_of([ECHOING_HAT, HAT], ping_pong);
    let echoing = echo_of([HAT, ECHOING_HAT], ping_pong);
    let on_the_beat = echo_of([HAT, ECHOING_HAT], steady);
    println!("plain {plain:.1}, echoing {echoing:.1}, on the beat {on_the_beat:.1} dB");
    assert!(echoing > plain + 14.0);
    assert!(on_the_beat > plain + 6.0 && on_the_beat < echoing);
}

#[test]
fn echoes_get_no_deep_bass() {
    // It has no low cut that would reach there by itself.
    const BASS: Element = Element::Bass;
    let sound = |_: Element, time: f64| {
        let tones = [50.0, 400.0].map(|hertz| 0.1 * (TAU * hertz * time).sin());
        [tones.iter().sum(); 2]
    };
    for hertz in RATES {
        for (echo, tap) in SHORT {
            let sending = Event::Instrument {
                element: BASS,
                instrument: InstrumentId::Rubber,
                gradual: false,
            };
            let events = vec![
                at(0.0, sending),
                at(0.0, Event::ShortEcho(echo)),
                at(FIRST, strike(BASS, 1, 33)),
            ];
            let controls = controls(BASS, 60);
            let mut stage = Stage::new(rate(hertz), controls, events, &[tap], playing(sound));
            let _ = stage.listen(8.0, [tap]);
            let [heard] = stage.listen(4.0, [tap]);
            let [low, high] = [50.0, 400.0].map(|of| tone(&heard, of, hertz)[0]);
            assert!(
                high > -90.0 && low < high - 20.0,
                "{echo:?}, {hertz} Hz: {low} {high}"
            );
        }
    }
}

#[test]
fn phrase_comes_back_as_often_as_asked_and_then_there_is_silence() {
    let cases = [(1, 3), (4, 3), (16, 2), (32, 1)].into_iter();
    each(at_rates(cases), |(hertz, (seconds, count))| {
        let events = vec![
            instrument(ELEMENT),
            at(1.0, opens(seconds, count)),
            at(1.0, strike(ELEMENT, 1, 69)),
        ];
        let controls = controls(ELEMENT, 60);
        let mut stage = Stage::new(rate(hertz), controls, events, &[LONG], striking(stroke));
        let _ = stage.listen(1.0, [LONG]);
        let seconds = f64::from(seconds);
        let [heard] = stage.listen(seconds * f64::from(count + 1), [LONG]);
        let mut levels = Vec::new();
        for number in 0..=count {
            let start = seconds * f64::from(number);
            let rests = if number == 0 { 0.0 } else { 0.35 };
            let pause = between(&heard, start + rests, start + seconds - 0.001, hertz);
            assert!(pause.peak() < 1e-4, "after {number}: {}", pause.peak());
            if number > 0 {
                let repeat = between(&heard, start, start + 0.3, hertz);
                levels.push(tone(&repeat, 400.0, hertz)[0]);
            }
        }
        assert!(levels[0] > -30.0, "{levels:?}");
        for pair in levels.windows(2) {
            let step = pair[0] - pair[1];
            assert!((step - 6.02).abs() < 0.05, "{hertz} Hz: {levels:?}");
        }
    });
}

#[test]
fn level_of_the_long_echo_moves_slowly() {
    let level = |seed, seconds| {
        let opened = SampleTime(seconds * SECOND);
        20.0 * level(Chance::new(seed), opened).log10()
    };
    let mut all = Vec::new();
    for seed in 1..=100 {
        // An hour with a phrase every two minutes.
        let hour: Vec<_> = (0..30).map(|phrase| level(seed, 120 * phrase)).collect();
        let loudest = hour.iter().copied().fold(f32::MIN, f32::max);
        let faintest = hour.iter().copied().fold(f32::MAX, f32::min);
        assert!(loudest - faintest > 2.0, "seed {seed}: {hour:?}");
        all.push(hour);
    }
    let middle = |mut values: Vec<f32>| {
        values.sort_by(f32::total_cmp);
        values[values.len() / 2]
    };
    let steps = all.iter().flat_map(|hour| hour.windows(2));
    let step = middle(steps.map(|pair| (pair[1] - pair[0]).abs()).collect());
    let apart = all.iter().flat_map(|hour| hour.iter().zip(&hour[15..]));
    let apart = middle(apart.map(|(a, b)| (a - b).abs()).collect());
    println!("{step} dB from phrase to phrase, {apart} dB half an hour apart");
    assert!(2.0 * step < apart, "{step} {apart}");
    let all = all.concat();
    assert!(all.iter().all(|level| (-5.0..=0.0).contains(level)));
    let usual = middle(all);
    assert!((usual + 2.5).abs() < 0.3, "{usual} dB in the middle");
}

#[test]
fn long_echo_falls_silent_without_a_click_and_forgets_the_phrase() {
    for hertz in RATES {
        let events = vec![
            instrument(ELEMENT),
            at(1.0, opens(1, 3)),
            at(1.0, strike(ELEMENT, 1, 69)),
            at(6.0, Event::LongEcho(LongEcho::Ends)),
            at(8.0, opens(1, 3)),
        ];
        let taps = [DRY, LONG];
        let controls = controls(ELEMENT, 60);
        let mut stage = Stage::new(rate(hertz), controls, events, &taps, striking(hum));
        let _ = stage.listen(5.0, taps);
        let [_, before] = stage.listen(1.0, taps);
        let [_, fading] = stage.listen(2.0, taps);
        let [dry, after] = stage.listen(6.0, taps);
        assert!(before.peak() > 0.01);
        let begins = between(&fading, 0.0, 0.2, hertz).peak();
        assert!(begins > 0.8 * before.peak(), "no sudden cut");
        // The note goes on, but no other one belongs to the phrase that follows.
        assert!(dry.peak() > 0.05);
        assert!(after.peak() < 1e-3, "{hertz} Hz: {}", after.peak());
        let usual = before.sharpest_bend();
        assert!(before.then(fading).then(after).sharpest_bend() < 1.05 * usual);
    }
}

/// Plays bells before, during and after a phrase, as far as they are wanted. Returns the bells and
/// the long echo.
fn bells_around_a_phrase(hertz: u32, is_repeated: bool, is_around: bool) -> [Recording; 2] {
    let first = Event::Instrument {
        element: ELEMENT,
        instrument: InstrumentId::SmallGlass,
        gradual: false,
    };
    let events = [
        (0.0, first, true),
        (0.1, strike(ELEMENT, 1, 69), is_around),
        (2.1, opens(3, 2), is_repeated),
        (2.1, strike(ELEMENT, 2, 74), true),
        (4.3, strike(ELEMENT, 3, 76), true),
        (6.0, Event::LongEcho(LongEcho::Closes), is_repeated),
        (6.1, strike(ELEMENT, 4, 81), is_around),
    ];
    let wanted = events.into_iter().filter(|(.., is_wanted)| *is_wanted);
    let events = wanted.map(|(seconds, event, _)| at(seconds, event));
    let taps = [DRY, LONG];
    let controls = controls(ELEMENT, 60);
    Stage::new(rate(hertz), controls, events.collect(), &taps, graph::types).listen(10.0, taps)
}

#[test]
fn long_echo_repeats_the_phrase_alone_and_leaves_the_notes_as_they_are() {
    for hertz in RATES {
        let [bells, all] = bells_around_a_phrase(hertz, true, true);
        let [_, phrase] = bells_around_a_phrase(hertz, true, false);
        assert!(phrase.peak() > 1e-3);
        assert!(all == phrase, "notes before and after the phrase");
        let [unchanged, nothing] = bells_around_a_phrase(hertz, false, true);
        assert!(nothing.peak() <= 0.0);
        let apart = bells.left.iter().zip(&unchanged.left).map(|(a, b)| a - b);
        let apart = peak(&apart.collect::<Vec<_>>());
        assert!(bells.peak() > 0.01 && apart < 1e-6, "{hertz} Hz: {apart}");
    }
}
