//! Instruments that turn into others.

use std::sync::OnceLock;

use soundscape_engine::{
    Transport,
    audio::{BLOCK, Rate},
    chance::Chance,
    element::Element,
    event::{Event, Note, NoteId, TimedEvent, Velocity},
    harmony::Pitch,
    instruments::{InstrumentId, Profile},
    test_sound::{Recording, distance, each},
};

use super::{Solo, held};
use crate::{clock::Clock, direct::Direct};

/// Every pair of held instruments that can turn into each other.
fn morphs() -> impl Iterator<Item = [InstrumentId; 2]> {
    let pairs = held().flat_map(|a| held().map(move |b| [a, b]));
    pairs.filter(|&[a, b]| (a as u8) < b as u8 && a.resembles(b))
}

/// A profile in which nothing moves by itself, so that only the way to another one counts.
fn still(id: InstrumentId) -> Profile {
    let mut profile = id.definition().profile;
    (profile.motion, profile.tide, profile.gusts) = (0.0, 0.0, 0.0);
    profile
}

/// What the ear notices about a sound that does not change.
struct Impression {
    loudness: f32,
    colors: [f64; 30],
    tremble: f64,
}

impl Impression {
    /// Of an instrument as it is with this profile.
    fn of(id: InstrumentId, profile: &Profile) -> Self {
        let mut solo = Solo::playing_as(id, profile);
        let is_plucked = profile.sustain <= 0.0;
        if !is_plucked {
            solo.settle();
        }
        // Noise takes longer to show its level.
        let element = id.definition().element;
        let is_noise = matches!(element, Element::Noise | Element::TunedNoise);
        let heard = solo.play(if is_noise { 60.0 } else { 11.0 });
        Self {
            loudness: heard.loudness(),
            colors: heard.colors(),
            tremble: if is_plucked { 0.0 } else { heard.tremble() },
        }
    }
}

#[test]
fn every_morph_is_even_from_end_to_end() {
    const STEPS: usize = 4;
    // An instrument is at the end of many ways.
    let ends = InstrumentId::ALL.map(|_| OnceLock::new());
    let end = |id: InstrumentId| ends[id as usize].get_or_init(|| Impression::of(id, &still(id)));
    each(morphs(), |[id, other]| {
        let [from, to] = [id, other].map(still);
        let between = (1..STEPS).map(|step| step as f32 / STEPS as f32);
        let between: Vec<_> = between
            .map(|progress| Impression::of(id, &from.blend(&to, progress)))
            .collect();
        let mut way = vec![end(id)];
        way.extend(&between);
        way.push(end(other));

        let loudness: Vec<_> = way.iter().map(|heard| heard.loudness).collect();
        let rise = (loudness[STEPS] - loudness[0]) / STEPS as f32;
        let uneven = (0..=STEPS).map(|step| loudness[0] + rise * step as f32 - loudness[step]);
        let uneven = uneven.fold(0.0, |most: f32, off| most.max(off.abs()));
        let apart = way
            .windows(2)
            .map(|pair| distance(&pair[0].colors, &pair[1].colors));
        let largest = apart.fold(0.0, f64::max);
        let whole = distance(&way[0].colors, &way[STEPS].colors);
        let tremble = way.iter().map(|heard| heard.tremble).fold(0.0, f64::max);
        println!(
            "{id:?} to {other:?}: {uneven:.1} dB off, {largest:.2} of {whole:.2} in one step, \
             tremble {tremble:.3}"
        );
        assert!(uneven < 1.5, "{id:?} to {other:?}: {loudness:?}");
        // Breath or a band that comes from silence is noticed early, however evenly it grows. Pairs
        // that differ much may therefore take more than others in one step.
        assert!(largest < 0.4_f64.max(whole * 0.65), "{id:?} to {other:?}");
        let has_breath = from.air > 0.0 || to.air > 0.0;
        let limit = if has_breath { 0.03 } else { 0.025 };
        assert!(tremble < limit, "{id:?} to {other:?}");
    });
}

#[test]
fn note_held_through_a_morph_ends_like_one_that_starts_after_it() {
    const STEPS: usize = 700;
    let is_steady = |id: InstrumentId| id.definition().profile.sustain > 0.0;
    let steady = morphs().filter(|&[a, b]| is_steady(a) && is_steady(b));
    each(steady, |[id, other]| {
        let [from, to] = [id, other].map(still);
        let mut along = Solo::playing_as(id, &from);
        along.settle();
        let mut heard = along.play(1.0);
        let usual = heard.sharpest_bend();
        for step in 1..=STEPS {
            along.profile = match step {
                STEPS => to,
                _ => from.blend(&to, step as f32 / STEPS as f32),
            };
            // As long as a profile stays as it is.
            heard = heard.then(along.play(32.0 * BLOCK as f32 / 48_000.0));
        }
        let mut fresh = Solo::playing_as(other, &to);
        let [along, fresh] = [&mut along, &mut fresh].map(|solo| {
            solo.play(to.attack * 2.5 + 5.0);
            solo.play(60.0)
        });
        let louder = along.loudness() - fresh.loudness();
        let bend = heard.sharpest_bend() / usual.max(fresh.sharpest_bend());
        println!("{id:?} to {other:?}: {louder:.2} dB, bends {bend:.2} times as sharply");
        // A note keeps the loudness that the first instrument gave its pitch.
        assert!(louder.abs() < 2.0, "{id:?} to {other:?}: {louder} dB");
        assert!(bend < 2.0, "{id:?} to {other:?} clicks: {bend}");
    });
}

/// What an instrument of Soundscape's own plays, with the same drift as none.
fn own(id: InstrumentId, pitch: u8, seconds: f32) -> Recording {
    let clock = Clock::new(soundscape_engine::time::SampleTime(0), Rate::CLOCK);
    let mut direct = Direct::new(id, clock, Chance::new(1));
    let mut now: Transport = direct.music.transport;
    let note = Note {
        id: NoteId(1),
        element: id.definition().element,
        pitch: Pitch(pitch),
        velocity: Velocity(100),
    };
    let mut events = vec![TimedEvent {
        time: now.time(),
        event: Event::NoteOn(note),
    }];
    let mut heard = Recording::default();
    for _ in 0..(seconds * 48_000.0) as usize / BLOCK {
        heard.push(&direct.block(now, &events, 0.5));
        events.clear();
        now = now.after_block();
    }
    heard
}

#[test]
fn slow_analogue_sounds_nearly_like_velvet_which_is_made_in_another_way() {
    /// Seconds of each stretch that is compared, just enough for the colors.
    const STRETCH: f32 = 0.342;
    const STRETCHES: usize = 8;
    for pitch in [31, 35, 38, 43] {
        let seconds = STRETCH * STRETCHES as f32 + 0.1;
        let mut solo = Solo::new(InstrumentId::SlowAnalogue);
        solo.press(pitch);
        let sounds = [
            solo.play(seconds),
            own(InstrumentId::Velvet, pitch, seconds),
        ];
        let apart = (0..STRETCHES).map(|stretch| {
            let start = stretch as f32 * STRETCH;
            let [a, b] = sounds
                .each_ref()
                .map(|heard| heard.between(start, start + STRETCH).colors());
            distance(&a, &b)
        });
        let apart = apart.sum::<f64>() / STRETCHES as f64;
        println!("{pitch}: {apart:.2}");
        assert!(apart < 0.15, "{pitch}: {apart}");
    }
}
