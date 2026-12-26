//! Checks hours of music for what a listener would notice over a working day.
//!
//! Run with `--nocapture` to see the figures.

mod common;

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use common::{Desk, Played, SECOND, Transcript, amount, everyday};
use soundscape_engine::{
    element::Element,
    event::Event,
    harmony::{HarmonicPlan, Mode, Pitch, PitchClass},
    scenes::{BassStyle, ControlChange, Controls},
    time::Tempo,
};

const HOURS: u64 = 3;
const SEEDS: [u32; 3] = [1, 2, 3];
const PITCHED: [Element; 5] = [
    Element::Drone,
    Element::Pads,
    Element::Bass,
    Element::Bells,
    Element::Leads,
];

fn play(seed: u32, controls: Controls, hours: u64) -> Transcript {
    Desk::new(seed, controls).play(hours * 3600).transcript()
}

/// The Everyday scene for every seed.
static EVERYDAY: LazyLock<Vec<Transcript>> = LazyLock::new(|| {
    let play = |seed| play(seed, everyday(), HOURS);
    SEEDS.into_iter().map(play).collect()
});

/// Two hours of the music of each of the [`settings`].
static OTHERS: LazyLock<Vec<(Controls, Transcript)>> = LazyLock::new(|| {
    let settings = settings().into_iter().zip(2..);
    settings
        .map(|(controls, seed)| (controls, play(seed, controls, 2)))
        .collect()
});

/// Music of settings far apart, the Everyday scene among them.
fn varied() -> impl Iterator<Item = (Controls, &'static Transcript)> {
    let others = OTHERS.iter().map(|(controls, music)| (*controls, music));
    [(everyday(), &EVERYDAY[0])].into_iter().chain(others)
}

fn seconds(samples: u64) -> f64 {
    samples as f64 / SECOND as f64
}

/// Groups of notes that follow each other within three seconds.
fn figures<'a>(notes: impl Iterator<Item = &'a Played>) -> usize {
    let mut last_end = None;
    notes
        .filter(|note| {
            let joins = last_end.is_some_and(|end| note.start < end + 3 * SECOND);
            last_end = Some(note.end);
            !joins
        })
        .count()
}

/// The longest time in seconds without the start of one of these notes.
fn longest_gap<'a>(notes: impl Iterator<Item = &'a Played>) -> f64 {
    let starts: Vec<_> = notes.map(|note| note.start).collect();
    let gaps = starts.windows(2).map(|pair| pair[1] - pair[0]);
    seconds(gaps.max().expect("several notes"))
}

/// Share of the time in which an element holds a note.
fn sounding<'a>(notes: impl Iterator<Item = &'a Played>, hours: u64) -> f64 {
    let held = notes.map(|note| note.end - note.start).sum::<u64>();
    seconds(held) / (hours * 3600) as f64
}

fn assert_within(name: &str, value: f64, range: std::ops::RangeInclusive<f64>) {
    println!("{name}: {value:.2}");
    assert!(
        range.contains(&value),
        "{name} is {value}, not in {range:?}"
    );
}

#[test]
fn everyday_has_the_intended_density() {
    for (seed, music) in SEEDS.iter().zip(EVERYDAY.iter()) {
        println!("seed {seed}");
        let hours = HOURS as f64;
        let per_hour = |element| music.of(element).count() as f64 / hours;
        let events = |note: &&Played| matches!(note.element, Element::Bells | Element::Leads);
        let events = || music.notes.iter().filter(events);

        let chords = music.chords();
        for pair in chords.windows(2) {
            let length = seconds(pair[1].0 - pair[0].0);
            assert!((20.0..=60.0).contains(&length), "a chord of {length} s");
        }
        assert_within("chords per hour", chords.len() as f64 / hours, 75.0..=110.0);
        let changes = |what: fn(&(u64, HarmonicPlan)) -> PitchClass| {
            chords
                .windows(2)
                .filter(|p| what(&p[0]) != what(&p[1]))
                .count() as f64
                / hours
        };
        let roots = changes(|chord| chord.1.chord.root);
        assert_within("root changes per hour", roots, 10.0..=30.0);
        let modes = chords.windows(2).filter(|p| p[0].1.mode != p[1].1.mode);
        assert_within(
            "mode changes per hour",
            modes.count() as f64 / hours,
            2.0..=8.0,
        );

        assert_within(
            "drone notes per hour",
            per_hour(Element::Drone),
            30.0..=65.0,
        );
        assert_within(
            "bass notes per hour",
            per_hour(Element::Bass),
            400.0..=1100.0,
        );
        assert_within(
            "bass sounding",
            sounding(music.of(Element::Bass), HOURS),
            0.6..=0.95,
        );
        assert_within(
            "bell strikes per hour",
            per_hour(Element::Bells),
            120.0..=250.0,
        );
        assert_within(
            "bell figures per hour",
            figures(music.of(Element::Bells)) as f64 / hours,
            60.0..=110.0,
        );
        assert_within(
            "lead notes per hour",
            per_hour(Element::Leads),
            60.0..=160.0,
        );
        assert_within(
            "lead phrases per hour",
            figures(music.of(Element::Leads)) as f64 / hours,
            15.0..=45.0,
        );
        assert_within(
            "longest wait for a bell or lead",
            longest_gap(events()),
            0.0..=130.0,
        );
        assert_within(
            "longest wait for a lead",
            longest_gap(music.of(Element::Leads)),
            0.0..=500.0,
        );
        assert_within(
            "longest wait for a bass note",
            longest_gap(music.of(Element::Bass)),
            0.0..=9.0,
        );
        assert_within(
            "bells or leads sounding",
            sounding(events(), HOURS),
            0.08..=0.3,
        );
    }
}

#[test]
fn everyday_never_repeats_like_a_loop() {
    /// Two bars at the default tempo.
    const CELL: u64 = 8 * SECOND;
    for music in EVERYDAY.iter() {
        let mut cells = vec![Vec::new(); (HOURS * 3600 * SECOND / CELL) as usize];
        for note in &music.notes {
            let start = (note.start % CELL, note.pitch, note.element as u8);
            cells[(note.start / CELL) as usize].push(start);
        }
        // For every period up to five minutes, the longest time that music equals what was
        // played one period before.
        let longest = (1..=300 * SECOND / CELL)
            .map(|period| {
                let same = cells
                    .iter()
                    .zip(&cells[period as usize..])
                    .map(|(a, b)| a == b);
                let mut run = 0;
                let runs = same.map(|same| {
                    run = if same { run + 1 } else { 0 };
                    run
                });
                runs.max().unwrap_or(0) * CELL
            })
            .max()
            .expect("several periods");
        assert_within("longest exact repetition", seconds(longest), 0.0..=90.0);

        // Every phrase of the leads is its own. Six notes that were heard three times or more are a
        // chance that one seed in 15 to 20 has in three hours.
        let leads: Vec<_> = music.of(Element::Leads).collect();
        let mut melodies: HashMap<Vec<Pitch>, usize> = HashMap::new();
        for window in leads.windows(6) {
            let pitches = window.iter().map(|note| note.pitch).collect();
            *melodies.entry(pitches).or_default() += 1;
        }
        let most = melodies.values().max().copied().unwrap_or(0);
        assert_within(
            "times a melody of six notes was heard",
            most as f64,
            1.0..=3.0,
        );
    }
}

/// Settings far apart, each of which leads to different music.
fn settings() -> [Controls; 3] {
    let mut plucked = everyday();
    plucked.bass_style = BassStyle::Plucked;
    plucked.pulse = amount(1000);
    plucked.eventfulness = amount(1000);
    plucked.tempo = Tempo::MAX;
    plucked.mode = Mode::Lydian;
    plucked.key_may_change = true;
    let mut slow = everyday();
    slow.pulse = amount(0);
    slow.eventfulness = amount(1000);
    slow.tempo = Tempo::MIN;
    slow.mode = Mode::Phrygian;
    slow.key = PitchClass::D.up(9);
    slow.key_may_change = true;
    let mut lively_bass = everyday();
    lively_bass.pulse = amount(1000);
    [plucked, slow, lively_bass]
}

/// Whether two notes that sound together are a semitone apart, or that and some octaves. The upper
/// one is then a semitone above, the harshest interval there is. A semitone below is a major
/// seventh, which is soft enough.
fn clash(a: Pitch, b: Pitch) -> bool {
    let (lower, upper) = (a.min(b), a.max(b));
    upper.class().above(lower.class()) == 1
}

#[test]
fn nothing_clashes_with_the_harmony_or_with_other_notes() {
    for (_, music) in varied() {
        let mut notes: Vec<_> = PITCHED.iter().flat_map(|&e| music.of(e)).copied().collect();
        notes.sort_by_key(|note| note.start);
        let mut sounding: Vec<Played> = Vec::new();
        for mut note in notes {
            let plan = music.plan_at(note.start);
            assert!(
                plan.chord.tones.contains(note.pitch.class()),
                "{note:?} {plan:?}"
            );
            if matches!(note.element, Element::Bells | Element::Leads) {
                note.end = music.faded(&note);
                if note.end > plan.chord_ends.0 {
                    assert!(
                        plan.next.tones.contains(note.pitch.class()),
                        "{note:?} {plan:?}"
                    );
                }
            }
            sounding.retain(|other| other.end > note.start);
            for other in &sounding {
                assert!(!clash(note.pitch, other.pitch), "{note:?} {other:?}");
            }
            sounding.push(note);
        }
    }
}

#[test]
fn notes_that_fit_go_on_when_the_chord_changes() {
    let rings_on = |music: &Transcript, note: &Played| {
        let plan = music.plan_at(note.start);
        note.end > plan.chord_ends.0 && note.pitch.class() != plan.next.root
    };
    let held_over = varied().map(|(_, music)| {
        let bells = music.of(Element::Bells);
        bells.filter(|note| rings_on(music, note)).count()
    });
    assert!(held_over.sum::<usize>() > 20);
}

#[test]
fn every_element_keeps_to_its_register() {
    for (_, music) in varied() {
        for (element, range) in [
            (Element::Drone, 48..=71),
            (Element::Pads, 50..=76),
            (Element::Bass, 31..=47),
            (Element::Bells, 67..=86),
            (Element::Leads, 60..=79),
        ] {
            let pitches = || music.of(element).map(|note| note.pitch.0);
            assert!(pitches().all(|pitch| range.contains(&pitch)), "{element:?}");
            let width = pitches().max().unwrap_or(0) - pitches().min().unwrap_or(0);
            assert!(width > (range.end() - range.start()) / 2, "{element:?}");
        }
    }
}

#[test]
fn bass_is_mostly_root_and_fifth() {
    let mut most_others: f64 = 0.0;
    for (_, music) in varied() {
        let mut roles = [0; 4];
        for note in music.of(Element::Bass) {
            let above = note
                .pitch
                .class()
                .above(music.plan_at(note.start).chord.root);
            let role = match above {
                0 if note.pitch.0 < 43 => 0,
                0 => 1,
                7 => 2,
                _ => 3,
            };
            roles[role] += 1;
        }
        let all: i32 = roles.iter().sum();
        let [root, octave, fifth, other] = roles.map(|count| f64::from(count) / f64::from(all));
        assert_within("bass: root", root, 0.4..=0.85);
        assert_within("bass: fifth", fifth, 0.1..=0.45);
        assert_within("bass: octave", octave, 0.005..=0.3);
        assert_within("bass: another note", other, 0.0..=0.15);
        most_others = most_others.max(other);
    }
    assert!(most_others > 0.02, "the bass knows more than two notes");
}

#[test]
fn pads_move_one_voice_at_a_time() {
    for (_, music) in varied() {
        let mut starts = HashMap::new();
        for note in music.of(Element::Pads) {
            *starts.entry(note.start).or_insert(0) += 1;
        }
        assert_eq!(starts.remove(&0), Some(4));
        assert!(starts.values().all(|&count| count == 1));
        assert_eq!(starts.len(), music.chords().len() - 1);
    }
}

#[test]
fn key_and_mode_move_by_one_note_and_only_where_allowed() {
    // Where neither may change, nothing does even at the highest temperature. The tests of the
    // temperature show that.
    let mut key_only = everyday();
    key_only.key_may_change = true;
    key_only.mode_may_change = false;
    let with_key = play(5, key_only, 2);
    let mut cases: Vec<(Controls, &Transcript)> = varied().collect();
    cases.push((key_only, &with_key));
    let (mut all_keys, mut all_modes) = (0, 0);
    for (controls, music) in cases {
        let chords = music.chords();
        let count = |changed: fn(&_, &_) -> bool| {
            chords
                .windows(2)
                .filter(|p| changed(&p[0].1, &p[1].1))
                .count()
        };
        let keys = count(|a: &HarmonicPlan, b| a.key != b.key);
        let modes = count(|a: &HarmonicPlan, b| a.mode != b.mode);
        assert_eq!(keys > 0, controls.key_may_change, "{keys} key moves");
        assert_eq!(modes > 0, controls.mode_may_change, "{modes} mode moves");
        if controls.key_may_change && controls.mode_may_change {
            (all_keys, all_modes) = (all_keys + keys, all_modes + modes);
        }
        println!("{keys} key and {modes} mode moves");
        let either = chords.windows(2).filter(|p| {
            let [from, to] = [p[0].1, p[1].1];
            (from.key, from.mode) != (to.key, to.mode)
        });
        let times: Vec<_> = either.map(|pair| pair[1].0).collect();
        let calm = |pair: &[u64]| pair[1] - pair[0] >= 6 * 60 * SECOND;
        assert!(times.windows(2).all(calm), "moves follow too soon");
        for pair in chords.windows(2) {
            let [from, to] = [&pair[0].1, &pair[1].1].map(|plan| plan.mode.scale(plan.key));
            assert!(from.without(to).len() <= 1);
        }
    }
    assert!(
        all_keys < all_modes,
        "the key moves less often than the mode"
    );
}

#[test]
fn bells_and_leads_take_turns() {
    for (controls, music) in varied() {
        let turn = 16 * SECOND * 60_000 / u64::from(controls.tempo.milli_bpm());
        let turns = |element| {
            let turns = music.of(element).map(move |note| note.start / turn);
            turns.collect::<HashSet<_>>()
        };
        assert!(turns(Element::Bells).is_disjoint(&turns(Element::Leads)));
        let late = |note: &&Played| (note.end - 1) / turn != note.start / turn;
        let events = music.of(Element::Bells).chain(music.of(Element::Leads));
        assert_eq!(events.filter(late).count(), 0, "a figure ends in its turn");
    }
}

#[test]
fn figures_start_anywhere_and_keep_their_notes() {
    let (controls, music) = &OTHERS[0];
    let turn = 16 * SECOND * 60_000 / u64::from(controls.tempo.milli_bpm());
    for (element, notes, pitches) in [(Element::Bells, 1, 9), (Element::Leads, 3, 9)] {
        let all: Vec<_> = music.of(element).collect();
        let figures: Vec<_> = all
            .chunk_by(|a, b| a.start / turn == b.start / turn)
            .collect();
        let first: HashSet<_> = figures.iter().map(|figure| figure[0].pitch).collect();
        assert!(first.len() >= pitches, "{element:?} starts on {first:?}");
        // At the edge of the range a line turns around instead of falling silent.
        let whole = figures.iter().filter(|figure| figure.len() >= notes);
        let share = whole.count() as f64 / figures.len() as f64;
        assert_within("share of whole figures", share, 0.97..=1.0);
    }
}

#[test]
fn listener_changes_never_break_the_rules() {
    let key = |semitones| ControlChange::Key(PitchClass::D.up(semitones));
    let tempo = |bpm| ControlChange::Tempo(Tempo::from_bpm(bpm));
    let changes = [
        key(6),
        tempo(118),
        ControlChange::Mode(Mode::Phrygian),
        ControlChange::KeyMayChange(true),
        tempo(31),
        key(1),
        ControlChange::ModeMayChange(false),
        ControlChange::Mode(Mode::Lydian),
        tempo(75),
        ControlChange::KeyMayChange(false),
        key(8),
    ];
    for seed in SEEDS {
        let mut desk = Desk::new(seed, everyday());
        desk.play(30);
        for (index, change) in changes.iter().cycle().take(80).enumerate() {
            desk.apply(*change).play([3, 41, 1, 97, 17][index % 5]);
        }
        let music = desk.transcript();
        for pair in music.chords().windows(2) {
            let length = seconds(pair[1].0 - pair[0].0);
            assert!((10.0..=60.0).contains(&length), "a chord of {length} s");
            let [from, to] = [&pair[0].1, &pair[1].1].map(|plan| plan.mode.scale(plan.key));
            assert!(from.without(to).len() <= 1);
        }
        for note in music
            .notes
            .iter()
            .filter(|note| PITCHED.contains(&note.element))
        {
            let tones = music.plan_at(note.start).chord.tones;
            assert!(tones.contains(note.pitch.class()));
        }
        let mut tempos = desk.events.iter().filter_map(|timed| match timed.event {
            Event::Tempo(tempo) => Some(tempo),
            _ => None,
        });
        assert_eq!(tempos.next_back(), Some(desk.controls.tempo));
    }
}
