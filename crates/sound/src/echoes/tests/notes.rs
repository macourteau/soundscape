//! What the echoes make of real instruments.

use soundscape_engine::{
    Music,
    chance::Chance,
    instruments::{InstrumentId, Turn, piano_partials},
    scenes::{Amount, Scene},
};

use super::*;
use crate::sends::to_long_echo;

/// A note that a short and the long echo repeat, a second after the start.
#[derive(Clone, Copy)]
struct Case {
    instrument: InstrumentId,
    key: u8,
    echo: ShortEcho,
    /// How far up the control of the echoes is.
    control: Amount,
    repeats: Repeats,
    /// When the note is released, if it is.
    ends: Option<f64>,
}

impl Case {
    /// Listens from the start of the note on, to the note and to an echo.
    fn listen(self, tap: Tap, seconds: f64) -> [Recording; 2] {
        let element = self.instrument.definition().element;
        let begins = Event::Instrument {
            element,
            instrument: self.instrument,
            gradual: false,
        };
        let opens = Event::LongEcho(LongEcho::Opens {
            element,
            repeats: self.repeats,
        });
        let id = NoteId(1);
        let ends = Event::NoteOff { element, id };
        let events = [
            at(0.0, begins),
            at(0.0, Event::ShortEcho(self.echo)),
            at(FIRST, opens),
            at(FIRST, strike(element, id.0, self.key)),
        ];
        let ends = self.ends.map(|seconds| at(FIRST + seconds, ends));
        let events = events.into_iter().chain(ends).collect();
        // A beat lasts a second.
        let controls = Controls {
            echo: self.control,
            ..controls(element, 60)
        };
        let taps = [Tap::Bus(BusId::Element(element)), tap];
        let mut stage = Stage::new(Rate::CLOCK, controls, events, &taps, graph::types);
        let _ = stage.listen(FIRST, taps);
        stage.listen(seconds, taps)
    }
}

/// How loud the first repeat of a short note is beside it, in decibels, if the send of the instrument
/// were as far open as its drift can make it, and the phrase one of the loudest.
fn loudest_first_repeat(instrument: InstrumentId, tap: Tap, control: Amount) -> f32 {
    let definition = instrument.definition();
    let echo = if tap == SHORT[1].1 {
        ShortEcho::PingPong
    } else {
        ShortEcho::Steady
    };
    // Of the drums, only this hat opens the send.
    let is_drum = definition.element == Element::Percussion;
    let case = Case {
        instrument,
        key: if is_drum { 44 } else { 69 },
        echo,
        control,
        repeats: Repeats {
            delay: SAMPLE_RATE,
            count: 1,
        },
        ends: Some(0.27),
    };
    let [note, repeats] = case.listen(tap, 2.0);
    let sent = Turn::none(instrument).profile(Chance::new(1), SampleTime(0));
    let most = definition.profile.echo_send * definition.drift.echo_send.exp2();
    let [most, sent] = [most, sent.echo_send].map(|amount| match tap {
        LONG => to_long_echo(amount),
        _ => amount,
    });
    let level = match tap {
        LONG => level(Chance::new(1), at(FIRST, opens(1, 1)).time),
        _ => 1.0,
    };
    let drifts = 20.0 * (most / (level * sent)).log10();
    let apart = echo.interval().beats() as f32;
    let repeat = repeats.between(apart, 2.0 * apart).loudness();
    repeat - note.between(0.0, apart).loudness() + drifts
}

#[test]
fn echoes_are_heard_and_no_first_repeat_is_louder_than_its_note() {
    let usual = Scene::Everyday.controls().echo;
    let echoing = InstrumentId::ALL.into_iter();
    let echoing = echoing.filter(|id| id.definition().profile.echo_send > 0.0);
    let cases = echoing.flat_map(|id| [SHORT[0].1, SHORT[1].1, LONG].map(|tap| (id, tap)));
    each(cases, |(id, tap)| {
        let most = loudest_first_repeat(id, tap, fixed(1000).high());
        println!("{id:?}, {tap:?}: at most {most:.1} dB");
        assert!(most <= 0.0, "{id:?}, {tap:?}: {most}");
        // Other sounds would cover weaker ones.
        if matches!(id.definition().element, Element::Bells | Element::Leads) {
            let usual = loudest_first_repeat(id, tap, usual);
            println!("{id:?}, {tap:?}: {usual:.1} dB in Everyday");
            // The owner found the grand piano synthetic with an echo as loud as others have.
            let is_grand = id == InstrumentId::GrandPiano;
            let faintest = if is_grand { -16.0 } else { -8.0 };
            // A phrase that comes back is an answer, and more of it has to be heard. That goes
            // for the loudest ones. Others may be faint.
            let faintest = if tap == LONG {
                faintest / 2.0
            } else {
                faintest
            };
            assert!(usual > faintest, "{id:?}, {tap:?}: {usual}");
        }
    });
}

/// A short echo in use, the echo that is measured, the seconds between its repeats, how many of them
/// are measured, and the least decibels that one may add to its note.
type RepeatCase = (ShortEcho, Tap, f32, u8, f64);

/// Tones are in step with the short echo in use. The bars of the long one can be a third of a cycle
/// off for tones that suit the ping-pong echo. A repeat then takes a part of the tone away.
const REPEATS: [RepeatCase; 4] = [
    (ShortEcho::Steady, SHORT[0].1, 1.0, 3, 0.0),
    (ShortEcho::PingPong, SHORT[1].1, 0.75, 3, 0.0),
    (ShortEcho::Steady, LONG, 4.0, 1, 0.0),
    (ShortEcho::PingPong, LONG, 4.0, 1, -1.7),
];

/// Plays one note into an echo. Says for every repeat and every tone how many decibels the repeat adds
/// to it, on two speakers and on one.
fn gained_by_repeats(
    instrument: InstrumentId,
    key: u8,
    (echo, tap, apart, repeats, _): RepeatCase,
    tones: impl Fn(&Music) -> Vec<f64>,
) -> Vec<(u8, usize, [f64; 2])> {
    let case = Case {
        instrument,
        key,
        echo,
        control: Scene::Everyday.controls().echo,
        repeats: Repeats {
            delay: 4 * SAMPLE_RATE,
            count: 1,
        },
        ends: None,
    };
    let [note, wet] = case.listen(tap, f64::from(apart) * f64::from(repeats + 1));
    let mut both = note.clone();
    add(&mut both, &wet);
    let music = Music {
        transport: Transport::start(Tempo::from_bpm(60)),
        short_echo: echo,
        ..Music::default()
    };
    let mut gained = Vec::new();
    for repeat in 1..=repeats {
        for (index, &hertz) in tones(&music).iter().enumerate() {
            // A lead first has to rise and stay at its pitch.
            let start = apart * f32::from(repeat) + 0.15;
            let levels = [Recording::clone, Recording::mono].map(|side| {
                [&note, &both].map(|heard| {
                    let part = side(&heard.between(start, start + 0.5 * apart));
                    level_at(&part.left, hertz)
                })
            });
            let added = levels.map(|[note, both]| both - note);
            gained.push((repeat, index + 1, added));
        }
    }
    gained
}

#[test]
fn melody_never_gets_quieter_when_its_repeat_arrives() {
    let melodic = InstrumentId::ALL
        .into_iter()
        .filter(|id| matches!(id.definition().element, Element::Bells | Element::Leads));
    let cases = melodic.flat_map(|id| [60, 69, 79].map(|key| (id, key)));
    each(cases, |(id, key)| {
        for case in REPEATS {
            let (echo, tap, .., least) = case;
            let tones = |music: &Music| vec![music.in_step(music.frequency(Pitch(key)))];
            for (repeat, _, gained) in gained_by_repeats(id, key, case, tones) {
                assert!(
                    gained.iter().all(|&gained| gained > least),
                    "{id:?}, {echo:?}, {tap:?}, {key}, repeat {repeat}: {gained:?}"
                );
            }
        }
    });
}

#[test]
fn no_partial_of_a_piano_gets_quieter_when_its_repeat_arrives() {
    // The filters of the echoes turn the highest partials further with every repeat. Nobody hears
    // that a single one of them is this many decibels quieter.
    const UNHEARD: f64 = 0.8;
    let pianos = [InstrumentId::FeltUpright, InstrumentId::GrandPiano].into_iter();
    let keys = pianos.flat_map(|id| (60..=79).step_by(4).map(move |key| (id, key)));
    each(keys, |(id, key)| {
        for case in REPEATS {
            let (echo, tap, .., least) = case;
            let tones = |music: &Music| {
                let partials = piano_partials(id, key, music);
                partials.into_iter().take(5).collect()
            };
            for (repeat, partial, gained) in gained_by_repeats(id, key, case, tones) {
                assert!(
                    gained.iter().all(|&gained| gained > least - UNHEARD),
                    "{id:?}, {echo:?}, {tap:?}, {key}, partial {partial}, repeat {repeat}: {gained:?}"
                );
            }
        }
    });
}
