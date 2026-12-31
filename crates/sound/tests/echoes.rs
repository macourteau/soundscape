//! What a listener hears of the shared echoes.
//!
//! Run with `--nocapture` to see the figures.

#[path = "../../engine/tests/common/mod.rs"]
mod common;

use common::{SECOND, amount, everyday};
use soundscape_engine::{
    Composition,
    audio::Rate,
    echo::{LongEcho, Repeats},
    event::Event,
    mixer::BusId,
    time::SampleTime,
};
use soundscape_sound::Performer;

/// The buses of the echoes.
const ECHOES: [BusId; 3] = [BusId::Echo, BusId::PingPongEcho, BusId::LongEcho];

/// The first phrase of a piece that the long echo repeats.
#[derive(Debug)]
struct Phrase {
    seed: u32,
    repeats: Repeats,
    opened: u64,
    /// The start and the end of each note.
    notes: Vec<[u64; 2]>,
}

impl Phrase {
    fn first_of(seed: u32) -> Option<Self> {
        let mut events = Vec::new();
        Composition::new(seed, everyday()).advance(SampleTime(60 * SECOND), &mut events);
        let mut after = events.iter();
        let (opened, of, repeats) = after.find_map(|timed| match timed.event {
            Event::LongEcho(LongEcho::Opens { element, repeats }) => {
                Some((timed.time.0, element, repeats))
            }
            _ => None,
        })?;
        let mut notes = Vec::new();
        while let Some(timed) = after.next() {
            match timed.event {
                Event::NoteOn(note) if note.element == of => {
                    let is_end = |event: &Event| matches!(event, Event::NoteOff { id, .. } if *id == note.id);
                    let end = after.clone().find(|timed| is_end(&timed.event))?;
                    notes.push([timed.time.0, end.time.0]);
                }
                Event::LongEcho(_) => break,
                _ => {}
            }
        }
        Some(Self {
            seed,
            repeats,
            opened,
            notes,
        })
    }

    /// One that begins early, so that there is little to play before it, and has at least this many
    /// notes, with time between their end and the first repeat.
    fn with(notes: usize) -> Self {
        let phrase = (0..200).filter_map(Self::first_of).find(|phrase| {
            let last = phrase.notes.iter().map(|[_, end]| end).max();
            let first_repeat = phrase.opened + u64::from(phrase.repeats.delay);
            phrase.opened < 20 * SECOND
                && phrase.notes.len() >= notes
                && last.is_some_and(|last| last + SECOND < first_repeat)
        });
        phrase.expect("some seed has one")
    }
}

/// A performer that goes on from the music at a moment.
fn joined(seed: u32, time: u64) -> Performer {
    let mut music = Composition::new(seed, everyday());
    music.advance(SampleTime(time), &mut Vec::new());
    Performer::with_stems(music, Rate::CLOCK, |_| {})
}

#[test]
fn long_repeats_come_back_from_the_music_alone() {
    let phrase = Phrase::with(3);
    println!("{phrase:?}");
    let delay = u64::from(phrase.repeats.delay);
    let [[first, _], .., [last, end]] = phrase.notes[..] else {
        panic!("several notes");
    };
    // Before the phrase, and in the middle of it. Then the notes to come are repeated, but not what
    // still rings of the earlier ones. Without any repeat, the rest would be at 0 dB.
    for (joins, repeated, most) in [
        (first - SECOND, first, -20.0),
        (last - SECOND / 10, last, -10.0),
    ] {
        let mut resumed = joined(phrase.seed, joins);
        let mut original = joined(phrase.seed, 0);
        while original.time() < resumed.time() {
            original.render();
        }
        for number in 1..=u64::from(phrase.repeats.count) {
            let (mut power, mut rest) = (0.0, 0.0);
            while original.time().0 < end + number * delay {
                original.render();
                resumed.render();
                if original.time().0 < repeated + number * delay {
                    continue;
                }
                let stems = [&original, &resumed].map(|performer| performer.stem(BusId::LongEcho));
                for (a, b) in stems[0].left.iter().zip(&stems[1].left) {
                    power += f64::from(*a).powi(2);
                    rest += f64::from(a - b).powi(2);
                }
            }
            let rest = 10.0 * (rest / power).log10();
            println!("joined at {joins}, repeat {number}: {rest:.1} dB");
            assert!(power > 0.01 && rest < most, "{power}, {rest} dB");
        }
    }
}

#[test]
fn echo_control_scales_every_echo_and_changes_no_notes() {
    let phrase = Phrase::with(1);
    let end = phrase.opened + u64::from(phrase.repeats.delay) + 5 * SECOND;
    let play = |echo| {
        let mut controls = everyday();
        controls.echo = amount(echo);
        let music = Composition::new(phrase.seed, controls);
        let mut performer = Performer::with_stems(music, Rate::CLOCK, |_| {});
        let mut events = Vec::new();
        let mut loudest = [0.0_f32; 3];
        while performer.time().0 < end {
            performer.render();
            events.extend_from_slice(performer.events());
            for (loudest, id) in loudest.iter_mut().zip(ECHOES) {
                *loudest = loudest.max(performer.stem(id).peak());
            }
        }
        (events, loudest)
    };
    let (events, silent) = play(0);
    let (same, quiet) = play(300);
    let (also, loud) = play(900);
    assert!(events == same && events == also);
    assert_eq!(silent, [0.0; 3]);
    let [steady, long] = [0, 2].map(|index| loud[index] / quiet[index]);
    assert!(steady > 1.4, "{quiet:?} {loud:?}");
    assert!((long / steady - 1.0).abs() < 0.01, "{quiet:?} {loud:?}");
}
