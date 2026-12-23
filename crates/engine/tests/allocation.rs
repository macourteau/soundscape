//! The whole engine allocates no memory while it plays.

use std::array;

use soundscape_engine::{
    Engine,
    audio::{BLOCK, SAMPLE_RATE},
    element::Element,
    event::Event,
    instruments::InstrumentSet,
    scenes::{Amount, BassStyle, ControlChange, LevelRange, Scene},
    time::Tempo,
};

/// What happened in a stretch of music.
#[derive(Debug, Default)]
struct Seen {
    chords: usize,
    bells: usize,
    leads: usize,
    instruments: usize,
}

impl Seen {
    fn add(&mut self, event: &Event) {
        match event {
            Event::Harmony(_) => self.chords += 1,
            Event::Instrument { .. } => self.instruments += 1,
            Event::NoteOn(note) if note.element == Element::Bells => self.bells += 1,
            Event::NoteOn(note) if note.element == Element::Leads => self.leads += 1,
            _ => {}
        }
    }
}

/// Changes of every kind for one round. Every element gets the next of its instruments.
fn changes(round: usize) -> [ControlChange; 12] {
    let elements = [
        Element::TunedNoise,
        Element::Drone,
        Element::Pads,
        Element::Bass,
        Element::Bells,
        Element::Leads,
    ];
    let amount = |thousandths| Amount::try_from(thousandths).expect("a valid amount");
    let odd = round % 2 == 1;
    let others = [
        ControlChange::Tempo(if odd { Tempo::MAX } else { Tempo::MIN }),
        ControlChange::Key(((round * 7 % 12) as u8).try_into().expect("a pitch class")),
        ControlChange::BassStyle([BassStyle::Long, BassStyle::Plucked][round % 2]),
        ControlChange::Eventfulness(amount(1000)),
        // The drone takes the low range while the bass is off.
        ControlChange::Level {
            element: Element::Bass,
            range: LevelRange::new(amount(0), amount(if odd { 0 } else { 600 })).expect("a range"),
        },
        ControlChange::Brightness(amount(if odd { 1000 } else { 0 })),
    ];
    array::from_fn(|index| match index.checked_sub(others.len()) {
        None => others[index],
        Some(index) => {
            let element = elements[index];
            let every = || InstrumentSet::all_for(element).iter();
            let next = every().nth(round % every().count());
            let allowed = next.into_iter().collect();
            ControlChange::Instruments { element, allowed }
        }
    })
}

#[test]
fn nothing_allocates_after_the_first_block() {
    const SECOND: usize = SAMPLE_RATE as usize / BLOCK;
    let mut engine = Engine::new(4, Scene::Everyday.controls());
    let mut seen = Seen::default();
    for round in 0..6 {
        let changes = changes(round);
        // An engine that continues from a snapshot has to find its room again.
        engine = Engine::restore(&engine.snapshot()).expect("a readable snapshot");
        engine.render();
        let allocations = allocation_counter::measure(|| {
            // The changes come one after the other, so that some meet in the middle of others.
            for second in 0..25 {
                if let Some(change) = changes.get(second) {
                    engine.apply(*change).expect("a valid change");
                }
                for _ in 0..SECOND {
                    engine.render();
                    engine
                        .events()
                        .iter()
                        .for_each(|timed| seen.add(&timed.event));
                }
            }
        });
        assert_eq!(allocations.count_total, 0, "round {round}");
    }
    assert!(
        seen.chords > 6 && seen.bells > 6 && seen.leads > 6,
        "{seen:?}"
    );
    assert!(seen.instruments > 20, "{seen:?}");
}
