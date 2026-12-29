//! Faults that were heard. Each has a passage of its own, because random pieces let them pass. The
//! notes are given, because the composer would play others as soon as anything about it changes, and
//! then these tests would pass whatever is wrong.

use super::{
    Finding, Kind, measure,
    scenario::{By, Passage, Stretch},
};
use soundscape_engine::{
    echo::{LongEcho, Repeats, ShortEcho},
    element::Element,
    event::Event,
    harmony::{Chord, PitchClass},
    instruments::{InstrumentId, InstrumentSet},
    scenes::Scene,
    test_sound::each,
    time::Tempo,
};

/// Fails with the strongest fault of this kind, if there is one. None is the whole mix.
fn assert_has_no(kind: Kind, element: Option<Element>, passage: &Passage) {
    let is_it = |finding: &Finding| (finding.kind, finding.element) == (kind, element);
    for by in By::ALL {
        assert_none(by, &passage.play(by), is_it);
    }
}

fn assert_none(by: By, stretch: &Stretch, is_it: impl Fn(&Finding) -> bool) {
    let found = measure(stretch).into_iter().filter(is_it);
    let strongest = found.max_by(|a, b| a.amount.total_cmp(&b.amount));
    let strongest = strongest.expect("something is measured");
    println!("{by:?}: {strongest}");
    assert!(!strongest.is_fault(), "{by:?}: {strongest}");
}

/// D major as it was heard in Still, held for half a minute.
fn major_chord(pads: InstrumentId) -> Passage {
    let notes = [50, 57, 66, 69].map(|key| (0.0, 30.0, key));
    let chord = Chord::new(PitchClass::D, &[4, 7]);
    Passage::new(Scene::Still, chord, 30).with(pads, 800, notes)
}

/// The fifth harmonic of D beats with the second of F sharp, 5.8 times a second at 740 Hz. Where they
/// do not settle on one pitch, this has 0.48.
#[test]
fn a_major_chord_on_warm_analogue_pads_does_not_trill() {
    let passage = major_chord(InstrumentId::WarmAnalogue);
    assert_has_no(Kind::Trill, Some(Element::Pads), &passage);
}

/// The same an octave higher, 11.7 times a second at 1480 Hz, and 0.19.
#[test]
fn a_major_chord_on_bowed_metal_does_not_trill() {
    let passage = major_chord(InstrumentId::BowedMetal);
    assert_has_no(Kind::Trill, Some(Element::Pads), &passage);
}

/// As it was heard in Everyday: the seventh harmonic of the low E lies 31 cents below the harmonics of
/// both Ds, and beats with them 21 times a second at 1175 Hz.
#[test]
fn a_seventh_harmonic_does_not_trill_beside_a_note() {
    let notes = [52, 62, 69, 74].map(|key| (0.0, 30.0, key));
    let chord = Chord::new(PitchClass::D.up(7), &[5, 7]);
    let passage = Passage::new(Scene::Everyday, chord, 30);
    let passage = passage.with(InstrumentId::WarmAnalogue, 800, notes);
    assert_has_no(Kind::Trill, Some(Element::Pads), &passage);
}

/// D major with its seventh, as it was heard in Still, with these pads.
fn major_seventh_chord(keys: [u8; 4]) -> Passage {
    let notes = keys.map(|key| (0.0, 30.0, key));
    let chord = Chord::new(PitchClass::D, &[4, 7, 11]);
    Passage::new(Scene::Still, chord, 30).with(InstrumentId::BowedMetal, 800, notes)
}

/// The octave of the low D and C sharp beat 16.5 times a second at 294 Hz.
#[test]
fn an_octave_does_not_trill_beside_a_note() {
    let passage = major_seventh_chord([50, 61, 66, 69]);
    assert_has_no(Kind::Trill, Some(Element::Pads), &passage);
}

/// Glassy was heard to trill in Deep: in its lowest octave, C sharp and D beat 16.5 times a second.
/// Where both are heard there, this has 0.49.
#[test]
fn a_major_seventh_chord_on_glassy_does_not_trill() {
    let chord = Chord::new(PitchClass::D, &[4, 7, 11]);
    let passage = Passage::new(Scene::Deep, chord, 30);
    let passage = passage.with(InstrumentId::Glassy, 800, [(0.0, 30.0, 60)]);
    assert_has_no(Kind::Trill, Some(Element::TunedNoise), &passage);
}

/// Bowed metal has a C sharp that beats with the D that tuned noise plays.
#[test]
fn tuned_noise_does_not_trill_with_the_pads() {
    let passage = major_seventh_chord([52, 61, 66, 69]);
    let passage = passage.with(InstrumentId::Aeolian, 800, [(0.0, 30.0, 60)]);
    assert_has_no(Kind::MixTrill, None, &passage);
}

/// The same C sharp with the octave of a drone.
#[test]
fn a_drone_does_not_trill_with_the_pads() {
    let passage = major_seventh_chord([52, 61, 66, 69]);
    let passage = passage.with(InstrumentId::BreathingOrgan, 800, [(0.0, 30.0, 50)]);
    assert_has_no(Kind::MixTrill, None, &passage);
}

/// A bell in Everyday was heard to break off. Repeats out of step with this one take 24 dB from its
/// tone at 587 Hz and 3.7 dB from that at 1175 Hz. If only the bell is not tuned to them, it is 7 dB
/// from the lower tone, and if only they are late, 6 dB from the upper one.
#[test]
fn an_echo_does_not_cancel_the_bell_that_it_repeats() {
    let chord = Chord::new(PitchClass::D, &[3, 7]);
    let bell = [(1.0, 4.0, 86)];
    let passage = Passage::new(Scene::Everyday, chord, 14).with(InstrumentId::Bronze, 600, bell);
    let cases = By::ALL.map(|by| (by, passage.play(by)));
    let tones = [587.3, 1174.7];
    for (tone, (by, stretch)) in tones
        .into_iter()
        .flat_map(|tone| cases.iter().map(move |case| (tone, case)))
    {
        assert_none(*by, stretch, |finding| {
            let is_tone = finding
                .hertz
                .is_some_and(|hertz| (hertz / tone - 1.0).abs() < 0.01);
            is_tone && (finding.kind, finding.element) == (Kind::Cancelled, Some(Element::Bells))
        });
    }
}

/// A bell that is struck again while it rings meets what is left of the strike before, and repeats of
/// both. Where every strike starts at the beginning of its cycle, this takes 6.8 dB from the hum.
#[test]
fn a_bell_does_not_cancel_the_strike_before_it() {
    let chord = Chord::new(PitchClass::D, &[2, 5, 7]);
    let strikes = (0..12).map(|i| 1.0 + 1.013 * f64::from(i));
    let strikes = strikes.map(|start| (start, start + 0.5, 76));
    let passage = Passage::new(Scene::Everyday, chord, 14).with(InstrumentId::Bronze, 600, strikes);
    assert_has_no(Kind::Cancelled, Some(Element::Bells), &passage);
}

/// The pickup of an electric piano makes a second harmonic of its own. Where it is not in step with the
/// tone of a note an octave above that still rings, this takes 11 dB from it.
#[test]
fn an_electric_piano_does_not_cancel_the_octave_above_a_note() {
    let chord = Chord::new(PitchClass::D, &[2, 5, 7]);
    let notes = [(1.0, 2.0, 72), (2.04, 3.0, 60)];
    let passage =
        Passage::new(Scene::Everyday, chord, 10).with(InstrumentId::ElectricPiano, 600, notes);
    assert_has_no(Kind::Cancelled, Some(Element::Leads), &passage);
}

/// For some seconds after a change of the short echo, notes still go to the one before. Where they are
/// tuned to the one to come, a repeat takes 13 dB from this one.
#[test]
fn the_echo_that_leaves_does_not_cancel_the_notes_that_it_repeats() {
    let chord = Chord::new(PitchClass::D, &[2, 5, 7]);
    let lead = [(2.0, 6.0, 71)];
    let passage = Passage::new(Scene::Everyday, chord, 10)
        .and(1.0, Event::ShortEcho(ShortEcho::PingPong))
        .with(InstrumentId::FeltPiano, 600, lead);
    assert_has_no(Kind::Cancelled, Some(Element::Leads), &passage);
}

/// The long echo repeats a phrase after whole bars. Where these are not as long as the intervals that
/// notes are tuned to, and are rounded before they are multiplied, it takes 11 dB from a bell that still
/// rings.
#[test]
fn the_long_echo_does_not_cancel_the_phrase_that_it_repeats() {
    let chord = Chord::new(PitchClass::D, &[2, 5, 7]);
    let short = ShortEcho::PingPong;
    let tempo = 111_000;
    let repeats = Repeats::every(1, Tempo::try_from(tempo).expect("a tempo"), short);
    let element = Element::Bells;
    let bells = [
        (30.5, 30.7, 79),
        (30.7, 30.9, 81),
        (30.9, 31.1, 86),
        (31.1, 31.3, 88),
    ];
    let passage = Passage::new(Scene::Everyday, chord, 44)
        .at_tempo(tempo)
        .and(0.0, Event::ShortEcho(short))
        .and(30.4, Event::LongEcho(LongEcho::Opens { element, repeats }))
        .with(InstrumentId::SmallGlass, 600, bells);
    assert_has_no(Kind::Cancelled, Some(element), &passage);
}

/// Where notes do not give way to the next one, some of these twelve start in step with what is left
/// of the one before and are up to 3.4 dB louder than either.
#[test]
fn a_long_bass_does_not_pile_up_on_the_note_before_it() {
    let chord = Chord::new(PitchClass::D, &[3, 7]);
    let notes = (0..12).map(|i| (2.0 * f64::from(i), 2.0 * f64::from(i + 1), 41));
    let passage = Passage::new(Scene::Everyday, chord, 24).with(InstrumentId::Hollow, 600, notes);
    assert_has_no(Kind::Overlap, Some(Element::Bass), &passage);
}

/// Where notes at one pitch only took over from each other in step, they were heard as a single long
/// one. Those of a bass with a slow attack then rose by 2.8 to 4.0 dB.
#[test]
fn a_repeated_bass_note_is_heard_as_another_one() {
    /// Seconds between notes.
    const EVERY: f64 = 3.0;
    let chord = Chord::new(PitchClass::D, &[3, 7]);
    let basses = InstrumentSet::all_for(Element::Bass).iter();
    let cases = basses.flat_map(|id| By::ALL.map(|by| (by, id)));
    each(cases, |(by, id)| {
        let notes = (0..5).map(|i| (EVERY * f64::from(i), EVERY * f64::from(i + 1), 38));
        let passage = Passage::new(Scene::Everyday, chord, 15).with(id, 600, notes);
        let stretch = passage.play(by);
        let bass = &stretch.parts[0].dry;
        for note in 1..5 {
            // Decibels of two cycles of the note, every 5 ms from the last ones before it.
            let level = |step: u8| {
                let start = (EVERY * f64::from(note) - 0.03) as f32 + 0.005 * f32::from(step);
                let part = bass.between(start, start + 0.0272).left;
                let power = part.iter().map(|sample| sample * sample).sum::<f32>();
                10.0 * (power / part.len() as f32).max(1e-12).log10()
            };
            let (mut lowest, mut rise) = (f32::MAX, 0.0_f32);
            for level in (0..80).map(level) {
                lowest = lowest.min(level);
                rise = rise.max(level - lowest);
            }
            let dip = level(0) - lowest;
            println!("{by:?}, {id:?} {note}: {dip:.1} dB down and {rise:.1} dB up");
            assert!(rise > 5.0, "{by:?}, {id:?} {note}: {rise:.1} dB");
        }
    });
}

/// Without a gain that makes room, the limiter takes 4 dB at once.
#[test]
fn the_master_does_not_pump_with_every_level_at_its_maximum() {
    let passage = Passage::of_everything(InstrumentId::Rubber, 1000);
    assert_has_no(Kind::Pumping, None, &passage);
}
