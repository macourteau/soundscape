//! What is heard of the mixer: the graph with sounds that show what becomes of them.

use std::f64::consts::TAU;

use soundscape_engine::{
    Music,
    audio::{Rate, SAMPLE_RATE},
    element::Element,
    event::{Event, Note, NoteId, TimedEvent, Velocity},
    harmony::Pitch,
    instruments::{InstrumentId, InstrumentSet},
    mixer::BusId,
    scenes::Controls,
    test_sound::{Recording, each, level_at, peak, spectrum},
    time::SampleTime,
};

use crate::{
    graph::{self, Tap},
    stage::{RATES, Stage, fixed, instrument, only, playing},
};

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
        let taps = [Tap::Tracks(element), Tap::Bus(BusId::Element(element))];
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
        let drone = [Tap::Bus(BusId::Element(Element::Drone))];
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
    let pads = [Tap::Bus(BusId::Element(Element::Pads))];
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

/// How far one element yields at 700 Hz to another that plays a tone, in decibels, from the start of
/// the tone on in stretches of a twentieth of a second. The tone begins after 3 seconds.
fn yielded(
    [yields, leads]: [Element; 2],
    rate: u32,
    hertz: f64,
    level: f64,
    lead_plays: f64,
    seconds: f64,
) -> Vec<f64> {
    let heard = [Tap::Bus(BusId::Element(yields))];
    let peak = 10.0_f64.powf(level / 20.0);
    let [alone, beside] = [0.0, peak].map(|peak| {
        let sound = move |element, time: f64| {
            if element == yields {
                [0.1 * sine(700.0, time); 2]
            } else if element == leads && (3.0..3.0 + lead_plays).contains(&time) {
                [peak * sine(hertz, time); 2]
            } else {
                [0.0; 2]
            }
        };
        let controls = only(&[(yields, 700), (leads, 1000)]);
        let events = Element::ALL.map(instrument).into();
        let mut stage = Stage::new(self::rate(rate), controls, events, &heard, playing(sound));
        stage.listen(3.0, heard);
        let [sound] = stage.listen(seconds, heard);
        sound
    });
    let stretch = rate as usize / 20;
    let [alone, beside] = [&alone, &beside].map(|heard| heard.left.chunks_exact(stretch));
    let level = |part| level_at(part, 700.0 * f64::from(SAMPLE_RATE) / f64::from(rate));
    alone
        .zip(beside)
        .map(|(a, b)| level(a) - level(b))
        .collect()
}

#[test]
fn others_yield_only_to_what_is_loud_around_the_middle() {
    let cases = [
        (700.0, -20.0, [2.9, 3.05]),
        // Halfway in decibels, and 3 decibels on.
        (700.0, -39.0, [1.4, 1.6]),
        (700.0, -36.0, [2.4, 2.7]),
        (700.0, -60.0, [-0.05, 0.05]),
        (60.0, -30.0, [-0.05, 0.5]),
        (9_000.0, -30.0, [-0.05, 0.5]),
    ];
    each(cases, |(hertz, level, [least, most])| {
        let last = *yielded(
            [Element::Pads, Element::Leads],
            48_000,
            hertz,
            level,
            3.0,
            3.0,
        )
        .last()
        .expect("some");
        println!("{hertz} Hz at {level} dB: {last:.2} dB");
        assert!(
            (least..most).contains(&last),
            "{hertz} Hz at {level} dB: {last}"
        );
    });
}

#[test]
fn noise_and_pads_yield_to_leads_and_bells() {
    let yields = [
        (Element::Noise, 3.0),
        (Element::TunedNoise, 3.0),
        (Element::Pads, 3.0),
        (Element::Drone, 0.0),
    ];
    let pairs = yields.map(|yields| [Element::Leads, Element::Bells].map(|to| (yields, to)));
    each(pairs.into_iter().flatten(), |((element, expected), to)| {
        let yielded = yielded([element, to], 48_000, 700.0, -20.0, 2.0, 2.0);
        let last = *yielded.last().expect("some");
        assert!(
            (last - expected).abs() < 0.1,
            "{element:?} to {to:?}: {last:.2} dB"
        );
    });
}

#[test]
fn others_yield_softly_and_do_not_come_back_in_a_rest() {
    each(RATES, |rate| {
        let yielded = yielded(
            [Element::Pads, Element::Leads],
            rate,
            700.0,
            -20.0,
            1.0,
            14.0,
        );
        let at = |seconds: f64| yielded[(20.0 * seconds) as usize];
        println!(
            "{rate} Hz: {:.2?}",
            [0.0, 0.1, 0.2, 0.9, 1.5, 3.0, 6.0, 13.9].map(at)
        );
        assert!(at(0.0) < 1.0 && at(0.9) > 2.9, "softly");
        assert!((2.1..2.7).contains(&at(1.5)), "half a second later");
        assert!((0.8..1.5).contains(&at(3.0)), "two seconds later");
        assert!(at(13.9).abs() < 0.05, "in the end hardly anything is left");
    });
}

#[test]
fn no_track_rumbles_below_its_low_cut() {
    /// Seconds for which a note is held, and in which it rings after that.
    const HELD: u64 = 2;
    /// Seconds that are measured, so that they have a power of two of samples. The notes are in the
    /// middle, because the window hides what is at the ends.
    const SECONDS: f64 = (1 << 20) as f64 / SAMPLE_RATE as f64;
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
            let begins = 3 + 2 * HELD * u64::from(number);
            [
                at(begins, note),
                at(begins + HELD, Event::NoteOff { element, id }),
            ]
        });
        // Tuned noise plays the chord.
        let harmony = Event::Harmony(Music::default().harmony);
        let first = [at(0, harmony), at(0, start)];
        let events = first.into_iter().chain(notes).collect();
        let stem = [Tap::Bus(BusId::Element(element))];
        let controls = only(&[(element, 1000)]);
        let mut stage = Stage::new(Rate::CLOCK, controls, events, &stem, graph::types);
        let [heard] = stage.listen(SECONDS, stem);
        let powers = spectrum(&heard.left);
        let lows = powers[SECONDS as usize..(cut * SECONDS) as usize].iter();
        let below = 10.0 * (lows.sum::<f64>() / powers.iter().sum::<f64>()).log10();
        println!("{instrument:?}: {below:.1} dB below {cut} Hz");
        // The loudest is the hammer of Felt upright, whose knock is meant to be heard. The wide bands of
        // Night air reach further down.
        let limit = if instrument == InstrumentId::NightAir {
            -24.0
        } else {
            -29.0
        };
        assert!(below < limit, "{instrument:?}: {below} dB");
    });
}

/// Levels of the bass in decibels, in steps of 50 ms, from the last one before its second note until a
/// second after it. The first note starts 3 seconds earlier.
fn around_a_change(
    instruments: [InstrumentId; 2],
    pitches: [u8; 2],
    velocities: [Option<u8>; 2],
) -> Vec<f64> {
    let element = Element::Bass;
    let mut events = Vec::new();
    let mut present = None;
    for (number, instrument) in (0_u8..).zip(instruments) {
        let place = usize::from(number);
        // Not where a block begins.
        let time = SampleTime(u64::from(number) * 3 * u64::from(SAMPLE_RATE) + 50);
        let change = (present.replace(instrument) != Some(instrument)).then_some(TimedEvent {
            time,
            event: Event::Instrument {
                element,
                instrument,
                gradual: false,
            },
        });
        let note = velocities[place].map(|velocity| TimedEvent {
            time,
            event: Event::NoteOn(Note {
                id: NoteId(number.into()),
                element,
                pitch: Pitch(pitches[place]),
                velocity: Velocity(velocity),
            }),
        });
        events.extend(change.into_iter().chain(note));
    }
    let stem = [Tap::Bus(BusId::Element(element))];
    let controls = only(&[(element, 1000)]);
    let mut stage = Stage::new(Rate::CLOCK, controls, events, &stem, graph::types);
    // Whole blocks, to just before the second note.
    let _ = stage.listen(2.944, stem);
    let [heard] = stage.listen(1.1, stem);
    let level = |part: &[f32]| {
        let power = part.iter().map(|s| f64::from(s * s)).sum::<f64>() / part.len() as f64;
        10.0 * power.max(1e-12).log10()
    };
    let steps = heard.left.as_chunks::<2_400>().0;
    steps.iter().map(|step| level(step)).collect()
}

#[test]
fn a_bass_note_takes_over_from_the_one_before_without_a_pile_or_a_hole() {
    let basses = InstrumentSet::all_for(Element::Bass);
    let others = basses.iter().filter(|&id| id != InstrumentId::Round);
    let others = others.map(|id| [InstrumentId::Round, id]);
    let cases = basses.iter().map(|id| [id, id]).chain(others);
    let cases = cases.flat_map(|case| [[38, 38], [38, 45], [45, 43]].map(|keys| (case, keys)));
    // Only on one instrument does a repeated note go on in step.
    let cases = cases.filter(|(case, keys)| case[0] == case[1] || keys[0] != keys[1]);
    each(cases, |(instruments, keys)| {
        // Far too soft to be heard, a first note still takes a voice. The second one then plays on the
        // same voice as after a loud one, and each has a pulse width of its own.
        let [both, before, after] = [
            [Some(100), Some(100)],
            [Some(100), None],
            [Some(1), Some(100)],
        ]
        .map(|velocities| around_a_change(instruments, keys, velocities));
        let highest = |levels: &[f64]| levels.iter().copied().fold(f64::MIN, f64::max);
        let lowest = both.iter().copied().fold(f64::MAX, f64::min);
        let pile = highest(&both) - highest(&before).max(highest(&after));
        let last = after.last().expect("a second of levels");
        let hole = before[0].min(*last) - lowest;
        let what = format!("{instruments:?} {keys:?}: {pile:.1} {hole:.1}");
        println!("{what}");
        assert!(pile < 1.5, "a pile: {what}");
        // While Sub changes slowly by a whole tone, its two notes are opposite for one step.
        assert!(hole < 4.0, "a hole: {what}");
    });
}
