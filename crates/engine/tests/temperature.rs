//! How far and how often the music changes, and what "Stay like this" and "Move on" do to it.
//!
//! Run with `--nocapture` to see the figures.

mod common;

use std::collections::HashSet;

use common::{Played, SECOND, Transcript, amount};
use soundscape_engine::{
    Engine,
    composer::Preview,
    element::{Element, PerElement},
    event::{Event, TimedEvent},
    harmony::{HarmonicPlan, Mode, PitchClass},
    instruments::{InstrumentId, InstrumentSet},
    scenes::{Change, ControlChange, Controls, Course, Moment, Scene},
    time::SampleTime,
};

const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;

/// The music of an engine without its sound.
#[derive(Clone)]
struct Music {
    preview: Preview,
    events: Vec<TimedEvent>,
    end: SampleTime,
}

impl Music {
    fn new(seed: u32, controls: Controls) -> Self {
        Self {
            preview: Engine::new(seed, controls).preview(),
            events: Vec::new(),
            end: SampleTime(0),
        }
    }

    fn play(&mut self, samples: u64) -> &mut Self {
        self.end = self.end + samples;
        self.preview.advance(self.end, &mut self.events);
        self
    }

    fn apply(&mut self, change: impl Into<Change>) -> &mut Self {
        self.preview.apply(change).expect("a valid change");
        self
    }

    fn transcript(&self) -> Transcript {
        Transcript::new(&self.events, self.end)
    }

    /// The instruments at a time, and the plan.
    fn moment(&self, time: SampleTime) -> Moment {
        let mut instruments = PerElement::<Option<InstrumentId>>::default();
        for change in self.instrument_changes(0, time.0 + 1) {
            instruments[change.1] = Some(change.2);
        }
        let plan = *self.transcript().plan_at(time.0);
        Moment {
            time,
            key: plan.key,
            mode: plan.mode,
            chord: plan.chord,
            instruments: instruments.iter().filter_map(|(_, &id)| id).collect(),
        }
    }

    fn instrument_changes(&self, from: u64, to: u64) -> Vec<(u64, Element, InstrumentId)> {
        let within = self
            .events
            .iter()
            .filter(|timed| (from..to).contains(&timed.time.0));
        let changes = within.filter_map(|timed| match timed.event {
            Event::Instrument {
                element,
                instrument,
                ..
            } => Some((timed.time.0, element, instrument)),
            _ => None,
        });
        changes.collect()
    }

    fn chords(&self, from: u64, to: u64) -> Vec<(u64, HarmonicPlan)> {
        let chords = self.transcript().chords().into_iter();
        chords
            .filter(|(start, _)| (from..to).contains(start))
            .collect()
    }
}

fn controls(temperature: u16) -> Controls {
    let mut controls = Scene::Everyday.controls();
    controls.temperature = amount(temperature);
    controls.key_may_change = true;
    controls
}

/// How often something differs from one chord to the next, per hour.
fn changes<T: PartialEq>(music: &Music, what: fn(&HarmonicPlan) -> T) -> f64 {
    let chords = music.transcript().chords();
    let changed = chords
        .windows(2)
        .filter(|p| what(&p[0].1) != what(&p[1].1))
        .count();
    changed as f64 / (music.end.0 / HOUR) as f64
}

#[test]
fn temperature_sets_how_much_changes_but_not_how_much_plays() {
    // At zero nothing changes, however long it plays.
    let played = [(0, 1), (100, 4), (420, 4), (1000, 4)].map(|(temperature, hours)| {
        let mut music = Music::new(1, controls(temperature));
        music.play(hours * HOUR);
        let instruments = music.instrument_changes(1, u64::MAX);
        for pair in instruments.windows(2) {
            assert!(pair[1].0 - pair[0].0 >= 4 * MINUTE);
        }
        let figures = [
            instruments.len() as f64 / hours as f64,
            changes(&music, |plan| plan.key),
            changes(&music, |plan| plan.mode),
            changes(&music, |plan| plan.chord.root),
            changes(&music, |plan| plan.chord.tones),
        ];
        println!(
            "temperature {temperature}, per hour: instruments {:.1}, keys {:.1}, modes {:.1}, \
             roots {:.1}, chords {:.1}",
            figures[0], figures[1], figures[2], figures[3], figures[4]
        );
        (figures, music.transcript())
    });
    let [frozen, low, usual, high] = played.each_ref().map(|(figures, _)| figures);
    assert!(frozen[..3].iter().all(|&changes| changes <= 0.0));
    for figure in 0..5 {
        assert!(low[figure] < usual[figure] && usual[figure] < high[figure]);
    }

    // The same rhythms, in the time that all have played.
    let starts = |music: &Transcript, element| {
        let starts = music.of(element).map(|note| note.start);
        starts.filter(|&start| start < HOUR).collect::<HashSet<_>>()
    };
    let [others @ .., (_, usual)] = played.each_ref();
    for (_, other) in others {
        for element in [Element::Bass, Element::Bells, Element::Leads] {
            let [other, usual] = [other, usual].map(|music| starts(music, element));
            let share =
                other.intersection(&usual).count() as f64 / other.len().max(usual.len()) as f64;
            println!("{element:?}: {share:.3} of {} notes", usual.len());
            // Now and then a chord has no place for a bell.
            assert!(share > 0.95, "{element:?}: {share}");
        }
    }
}

#[test]
fn temperature_never_takes_a_forbidden_way() {
    for seed in 0..2 {
        let mut fixed = controls(1000);
        fixed.key_may_change = false;
        fixed.mode_may_change = false;
        let mut music = Music::new(seed, fixed);
        music.play(20 * MINUTE);
        let moment = music.moment(music.end);
        music.apply(Change::Course(Course::MoveOn(moment)));
        music.play(HOUR);
        for (_, plan) in music.chords(0, u64::MAX) {
            assert_eq!((plan.key, plan.mode), (fixed.key, fixed.mode));
        }
    }
}

/// Notes of a chord that another one also has, as a share of the first.
fn shared(chord: &HarmonicPlan, moment: Moment) -> f64 {
    let tones = chord.chord.tones;
    tones.common(moment.chord.tones).len() as f64 / tones.len() as f64
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let values: Vec<_> = values.collect();
    values.iter().sum::<f64>() / values.len() as f64
}

#[test]
fn staying_keeps_the_harmony_and_the_instruments_near_the_moment() {
    let mut near = Vec::new();
    let mut free = Vec::new();
    for seed in 0..6 {
        let mut music = Music::new(seed, controls(1000));
        music.play(20 * MINUTE);
        let moment = music.moment(music.end);
        let mut undisturbed = music.clone();
        undisturbed.play(15 * MINUTE);
        music.apply(Change::Course(Course::Stay(moment)));
        music.play(15 * MINUTE);

        let from = 21 * MINUTE;
        let chords = music.chords(from, u64::MAX);
        for (_, plan) in &chords {
            assert_eq!((plan.key, plan.mode), (moment.key, moment.mode));
        }
        let different: HashSet<_> = chords.iter().map(|(_, plan)| plan.chord.root).collect();
        assert!(!different.is_empty());
        near.push(mean(chords.iter().map(|(_, plan)| shared(plan, moment))));
        let others = undisturbed.chords(from, u64::MAX);
        free.push(mean(others.iter().map(|(_, plan)| shared(plan, moment))));
        assert_eq!(music.instrument_changes(moment.time.0 + 1, u64::MAX), []);
        // The melody goes on as before.
        let melody = |note: &&Played| note.element == Element::Bells && note.start > from;
        let played = music.transcript();
        let bells: HashSet<_> = played
            .notes
            .iter()
            .filter(melody)
            .map(|n| n.pitch)
            .collect();
        assert!(bells.len() >= 4, "{bells:?}");
        // Later it moves again.
        music.play(20 * MINUTE);
        assert_ne!(music.instrument_changes(35 * MINUTE, u64::MAX), []);
    }
    let [near, free] = [near, free].map(|shares| mean(shares.into_iter()));
    println!("notes shared with the moment: {near:.2} while staying, {free:.2} otherwise");
    assert!(near > 0.7 && near > free + 0.1, "{near} {free}");
}

#[test]
fn staying_brings_back_what_has_changed_since_the_moment() {
    for seed in 0..4 {
        let mut music = Music::new(seed, controls(1000));
        music.play(10 * MINUTE);
        let then = music.moment(SampleTime(10 * MINUTE));
        music.play(12 * MINUTE);
        let changed = music.instrument_changes(10 * MINUTE + 1, u64::MAX);
        assert_ne!(changed, []);
        let stay = Course::Stay(Moment {
            time: music.end,
            ..then
        });
        music.apply(Change::Course(stay)).play(15 * MINUTE);
        let end = music.moment(music.end);
        assert_eq!((end.key, end.mode), (then.key, then.mode), "seed {seed}");
        assert_eq!(end.instruments, then.instruments, "seed {seed}");
        let back = music.instrument_changes(22 * MINUTE, u64::MAX);
        assert!(
            back.windows(2)
                .all(|pair| pair[1].0 - pair[0].0 >= 4 * MINUTE)
        );
    }
}

#[test]
fn staying_brings_back_the_kit_when_the_percussion_enters_again() {
    let kits = InstrumentSet::all_for(Element::Percussion);
    for seed in 0..2 {
        let mut music = Music::new(seed, Scene::Pulse.controls());
        // A stretch lasts at most 12 minutes, and the rest after it at least as long.
        music.play(13 * MINUTE);
        let now = music.moment(music.end);
        let current = now.instruments.common(kits).iter().next();
        for kit in kits.without(current.expect("a kit")).iter() {
            let mut music = music.clone();
            let others = now.instruments.iter().filter(|&id| !kits.contains(id));
            let then = Moment {
                instruments: others.chain([kit]).collect(),
                ..now
            };
            music
                .apply(Change::Course(Course::Stay(then)))
                .play(15 * MINUTE);
            let changes = music.instrument_changes(13 * MINUTE, u64::MAX).into_iter();
            let changes = changes.filter(|change| change.1 == Element::Percussion);
            let heard: Vec<_> = changes.map(|change| change.2).collect();
            assert_eq!(heard, [kit], "seed {seed}");
        }
    }
}

/// When the first stroke of each stretch of the percussion falls.
fn entries(music: &Music) -> Vec<u64> {
    let music = music.transcript();
    let strokes: Vec<_> = music
        .of(Element::Percussion)
        .map(|note| note.start)
        .collect();
    let stretches = strokes.chunk_by(|a, b| b - a < MINUTE);
    stretches.map(|stretch| stretch[0]).collect()
}

fn kit_changes(music: &Music) -> Vec<u64> {
    let changes = music.instrument_changes(1, u64::MAX).into_iter();
    let changes = changes.filter(|change| change.1 == Element::Percussion);
    changes.map(|change| change.0).collect()
}

#[test]
fn kits_never_change_while_the_percussion_plays() {
    let kits = InstrumentSet::all_for(Element::Percussion);
    let mut changes = 0;
    for seed in 0..4 {
        let mut controls = Scene::Pulse.controls();
        controls.temperature = amount(1000);
        let mut music = Music::new(seed, controls);
        // The first stretch lasts at least 7 minutes.
        music.play(2 * MINUTE);
        let now = music.moment(music.end);
        let others = now.instruments.iter().filter(|&id| !kits.contains(id));
        let other_kit = kits.iter().find(|&id| !now.instruments.contains(id));
        let then = Moment {
            instruments: others.chain(other_kit).collect(),
            ..now
        };
        for course in [Course::Free, Course::Stay(then), Course::MoveOn(now)] {
            let mut music = music.clone();
            music.apply(Change::Course(course)).play(2 * HOUR);
            let entries = entries(&music);
            for time in kit_changes(&music) {
                let enters = |entry: &u64| (time..time + MINUTE).contains(entry);
                assert!(entries.iter().any(enters), "seed {seed}, {course:?}");
                changes += 1;
            }
        }
    }
    assert!(changes > 20, "{changes}");
}

#[test]
fn moving_on_brings_another_kit_when_the_percussion_enters_again() {
    for seed in 0..4 {
        let mut controls = Scene::Pulse.controls();
        // By itself the music would keep its kit.
        controls.temperature = amount(0);
        let mut music = Music::new(seed, controls);
        let mut ahead = music.clone();
        let entry = entries(ahead.play(30 * MINUTE))[1];
        music.play(entry - 6 * MINUTE);
        let moment = music.moment(music.end);
        music
            .apply(Change::Course(Course::MoveOn(moment)))
            .play(12 * MINUTE);
        assert_eq!(kit_changes(&music).len(), 1, "seed {seed}");
    }
}

#[test]
fn staying_does_without_an_instrument_that_is_no_longer_allowed() {
    let mut music = Music::new(1, controls(420));
    music.play(5 * MINUTE);
    let now = music.moment(music.end);
    let of = |moment: Moment, element| {
        let theirs = InstrumentSet::all_for(element).common(moment.instruments);
        theirs.iter().next().expect("an instrument")
    };
    let other = |element| {
        let others = InstrumentSet::all_for(element).without(of(now, element));
        others.iter().next().expect("another instrument")
    };
    // The tuned noise may not have the instrument of the moment, the bells may.
    let elements = [Element::TunedNoise, Element::Bells];
    let mut then = now;
    for element in elements {
        let others = then.instruments.without(of(now, element)).iter();
        then.instruments = others.chain([other(element)]).collect();
    }
    let element = Element::TunedNoise;
    let allowed = [of(now, element)].into_iter().collect();
    music
        .apply(ControlChange::Instruments { element, allowed })
        .apply(Change::Course(Course::Stay(then)))
        .play(10 * MINUTE);
    let end = music.moment(music.end);
    assert_eq!(of(end, Element::TunedNoise), of(now, Element::TunedNoise));
    assert_eq!(of(end, Element::Bells), other(Element::Bells));
}

/// Controls with which only the leads have a choice of instruments: four in a row, of which each
/// one leads to its neighbours only.
fn choice_of_leads(temperature: u16) -> Controls {
    let mut controls = controls(temperature);
    for (element, allowed) in controls.instruments.iter_mut() {
        if element != Element::Leads {
            *allowed = allowed.iter().take(1).collect();
        }
    }
    controls.instruments[Element::Leads] = [
        InstrumentId::SoftPluck,
        InstrumentId::LongPluck,
        InstrumentId::SinePluck,
        InstrumentId::GlidingSine,
    ]
    .into_iter()
    .collect();
    controls
}

#[test]
fn music_goes_from_one_instrument_to_another_in_small_steps() {
    let mut music = Music::new(1, choice_of_leads(1000));
    music.play(8 * HOUR);
    let leads = music.events.iter().filter_map(|timed| match timed.event {
        Event::Instrument {
            element: Element::Leads,
            instrument,
            gradual,
        } => Some((instrument, gradual)),
        _ => None,
    });
    let leads: Vec<_> = leads.collect();
    let mut steps = HashSet::new();
    for pair in leads.windows(2) {
        let [(before, _), (after, gradual)] = [pair[0], pair[1]];
        assert!(before.leads_to(after), "{before:?} to {after:?}");
        // Different methods hand over, also across a bridge.
        assert_eq!(gradual, before.resembles(after), "{before:?} to {after:?}");
        steps.insert([before, after]);
    }
    assert_eq!(steps.len(), 6, "there and back between four in a row");
}

#[test]
fn moving_on_brings_an_instrument_that_is_not_near() {
    for seed in 0..12 {
        let mut music = Music::new(seed, choice_of_leads(0));
        music.play(5 * MINUTE);
        let moment = music.moment(music.end);
        music
            .apply(Change::Course(Course::MoveOn(moment)))
            .play(6 * MINUTE);
        let leads = InstrumentSet::all_for(Element::Leads).common(moment.instruments);
        let before = leads.iter().next().expect("a lead");
        let changes = music.instrument_changes(moment.time.0, u64::MAX);
        let (_, _, after) = changes[0];
        assert!(!before.leads_to(after), "{before:?} to {after:?}");
    }
}

#[test]
fn moving_on_leaves_the_harmony_and_three_instruments_behind() {
    let mut familiar = Vec::new();
    for seed in 0..8 {
        let mut music = Music::new(seed, controls(420));
        music.play(20 * MINUTE);
        let moment = music.moment(music.end);
        music.apply(Change::Course(Course::MoveOn(moment)));
        music.play(12 * MINUTE);

        let after = music.chords(20 * MINUTE + 75 * SECOND, 22 * MINUTE + 15 * SECOND);
        familiar.push(mean(after.iter().map(|(_, plan)| shared(plan, moment))));
        let there = after.last().expect("a chord").1;
        assert_ne!(
            (there.key, there.mode),
            (moment.key, moment.mode),
            "seed {seed}"
        );
        let count = |chord: &HarmonicPlan| shared(chord, moment);
        assert!(count(&there) < 0.7, "seed {seed}");

        let changed = music.instrument_changes(20 * MINUTE, u64::MAX);
        println!(
            "seed {seed}: {:?}",
            changed
                .iter()
                .map(|c| (c.0 / SECOND, c.2))
                .collect::<Vec<_>>()
        );
        assert!((2..=3).contains(&changed.len()), "seed {seed}");
        for (_, _, instrument) in &changed {
            assert!(!moment.instruments.contains(*instrument));
        }
        assert!(
            changed
                .windows(2)
                .all(|pair| pair[1].0 - pair[0].0 >= 4 * MINUTE)
        );
    }
    let familiar = mean(familiar.into_iter());
    println!("notes shared with the moment after moving on: {familiar:.2}");
    assert!(familiar < 0.4, "{familiar}");
}

#[test]
fn chosen_key_and_mode_win_over_the_moment() {
    let mut music = Music::new(3, controls(420));
    music.play(5 * MINUTE);
    let moment = music.moment(music.end);
    let key = PitchClass::D.up(1);
    music
        .apply(Change::Course(Course::Stay(moment)))
        .play(MINUTE)
        .apply(ControlChange::Key(key))
        .apply(ControlChange::Mode(Mode::Minor))
        .play(3 * MINUTE);
    for (_, plan) in music.chords(8 * MINUTE + 30 * SECOND, u64::MAX) {
        assert_eq!((plan.key, plan.mode), (key, Mode::Minor));
    }
}
