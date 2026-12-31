//! The basses.

use soundscape_engine::{
    audio::SAMPLE_RATE,
    element::Element,
    instruments::InstrumentId,
    test_sound::{Recording, each},
};

use super::{Solo, hertz, of, range};

/// The lowest D of a double bass with an extension, in hertz.
const D: f64 = 73.4;

/// The first seconds of a note.
fn note(id: InstrumentId, pitch: u8, seconds: f32) -> Recording {
    let mut solo = Solo::new(id);
    solo.press(pitch);
    solo.play(seconds)
}

/// After how many seconds a sound has reached this share of its highest peak.
fn there(heard: &Recording, share: f32) -> f32 {
    let height = heard.peak() * share;
    let there = heard.left.iter().position(|sample| sample.abs() > height);
    there.expect("it has a peak") as f32 / SAMPLE_RATE as f32
}

#[test]
fn basses_are_in_the_middle_and_reach_above_the_lowest_range() {
    each(of(Element::Bass), |id| {
        let heard = note(id, 38, 1.21).between(0.2, 1.2);
        assert!(heard.left == heard.right, "{id:?}");
        let harmonics = (2..=8).map(|n| heard.amplitude(D * f64::from(n)));
        let upper = harmonics.fold(0.0, f32::hypot) / heard.amplitude(D);
        println!("{id:?}: {upper:.2}");
        // Small speakers play the harmonics, from which the ear completes the note.
        assert!((0.2..2.0).contains(&upper), "{id:?}: {upper}");
    });
}

#[test]
fn no_bass_adds_a_third_or_a_seventh_to_the_chord() {
    // The fifth harmonic is a major third, also under a minor chord, and the seventh lies a third of
    // a semitone below a minor seventh. The ear is about 20 dB more sensitive there than at the note
    // itself.
    each(of(Element::Bass), |id| {
        let heard = note(id, 38, 0.56).between(0.05, 0.55);
        let [third, seventh] = [5.0, 7.0].map(|n| heard.amplitude(n * D) / heard.amplitude(D));
        println!("{id:?}: {third:.3} {seventh:.3}");
        assert!(third < 0.1 && seventh < 0.05, "{id:?}: {third} {seventh}");
    });
}

/// Those whose notes fade by themselves.
fn plucked() -> impl Iterator<Item = InstrumentId> {
    of(Element::Bass).filter(|id| id.definition().profile.sustain <= 0.0)
}

#[test]
fn plucked_basses_are_soon_at_their_height() {
    each(plucked(), |id| {
        let seconds = there(&note(id, 38, 1.0), 0.9);
        println!("{id:?}: {seconds:.3} s");
        assert!(seconds < 0.13, "{id:?}: {seconds} s");
    });
}

#[test]
fn plucked_basses_are_as_loud_as_each_other() {
    each(plucked(), |id| {
        let definition = id.definition();
        let [as_it_is, low, high] = [0.0, -1.0, 1.0].map(|place| {
            let profile = definition.profile.drifted(&definition.drift, |_, _| place);
            let mut solo = Solo::with(id, &profile, 0.5);
            let pitches = [38, 45, 33, 38, 41, 36];
            let heard = pitches.iter().fold(Recording::default(), |heard, &pitch| {
                solo.press(pitch);
                heard.then(solo.play(1.0))
            });
            heard.loudest() + 19.2
        });
        println!("{id:?}: {as_it_is:+.1} dB, with its drift {low:+.1} and {high:+.1}");
        assert!(as_it_is.abs() < 1.0, "{id:?}: {as_it_is} dB");
        // The attack of a note that fades by itself also decides how loud it gets.
        for drifted in [low, high] {
            let louder = drifted - as_it_is;
            assert!(louder.abs() < 1.2, "{id:?}: {louder} dB");
        }
    });
}

#[test]
fn upright_starts_at_once_and_bright_and_then_only_fades() {
    // As recordings of a real one do, which are at half of their height after 8 ms and have lost most
    // of what lies above the fourth harmonic after a tenth of a second.
    for pitch in [33, 38, 45] {
        let heard = note(InstrumentId::Upright, pitch, 1.0);
        let there = there(&heard, 0.5);
        assert!(there < 0.015, "{pitch}: {there} s");

        let parts = [0.0, 0.1, 0.2, 0.3, 0.4].map(|start| heard.between(start, start + 0.1));
        let peaks = parts.each_ref().map(Recording::peak);
        assert!(peaks.is_sorted_by(|a, b| a > b), "{pitch}: {peaks:?}");
        // Decibels of what lies above the fourth harmonic in a part, next to the whole of it.
        let [start, later] = [(0.0, 0.03), (0.1, 0.13)].map(|(from, to)| {
            let part = heard.between(from, to);
            part.share(4.5 * hertz(pitch), 4000.0)
        });
        println!("{pitch}: half after {there:.3} s, {start:.1} dB is high, then {later:.1}");
        assert!(
            start > -25.0 && later < start - 10.0,
            "{pitch}: {start} {later}"
        );
    }
}

#[test]
fn soft_upright_draws_less_attention_than_upright() {
    // What lies above 1 kHz in the attack, next to all of it, and how soon it is half as loud as it
    // gets.
    let [upright, soft] = [InstrumentId::Upright, InstrumentId::SoftUpright].map(|id| {
        let heard = note(id, 38, 1.0);
        let highs = heard.between(0.0, 0.05).share(1_000.0, 8_000.0);
        (highs, there(&heard, 0.5))
    });
    println!("{upright:.3?} and {soft:.3?}");
    assert!(soft.0 < upright.0 - 10.0, "{upright:?} {soft:?}");
    assert!(soft.1 > upright.1 + 0.01, "{upright:?} {soft:?}");
}

#[test]
fn overtones_of_sub_and_hollow_come_and_go_over_a_steady_note() {
    for (id, overtone) in [(InstrumentId::Sub, 2.0), (InstrumentId::Hollow, 3.0)] {
        let mut solo = Solo::new(id);
        solo.press(38);
        solo.play(10.0);
        let levels: Vec<_> = (0..60)
            .map(|_| {
                let heard = solo.play(1.0);
                [1.0, overtone].map(|n| 20.0 * heard.amplitude(n * D).log10())
            })
            .collect();
        let [note, overtone] = [0, 1].map(|place| {
            let levels: Vec<_> = levels.iter().map(|level| level[place]).collect();
            range(&levels)
        });
        println!("{id:?}: {note:.2} dB, overtone {overtone:.1} dB");
        // It gives way a little while the overtone is strong, too slowly to be noticed.
        assert!(note < 1.5, "{id:?}: {note} dB");
        assert!((3.0..12.0).contains(&overtone), "{id:?}: {overtone} dB");
    }
}

#[test]
fn repeated_note_takes_over_from_the_one_that_gives_way_to_it() {
    // How the two add up depends on how long the first one has lasted.
    each(0..12_u8, |take| {
        let mut profile = InstrumentId::Round.definition().profile;
        // The level stays the same, but for what the two do to each other.
        (profile.sustain, profile.sweep) = (1.0, 0.0);
        let mut solo = Solo::with(InstrumentId::Round, &profile, 0.5);
        solo.press(38);
        solo.play(3.0 + 0.017 * f32::from(take));
        let steady = solo.play(0.5).amplitude(D);
        solo.press(38);
        let levels = [0; 20].map(|_| 20.0 * (solo.play(0.05).amplitude(D) / steady).log10());
        let lowest = levels.into_iter().fold(f32::MAX, f32::min);
        let highest = levels.into_iter().fold(f32::MIN, f32::max);
        let what = format!("{take}: {lowest:.1} to {highest:.1} dB");
        println!("{what}");
        assert!(lowest > -3.0 && highest < 4.0, "{what}");
    });
}
