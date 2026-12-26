//! Faults that were heard. Each has a passage of its own, because random pieces let them pass. The
//! notes are given, because the composer would play others as soon as anything about it changes, and
//! then these tests would pass whatever is wrong.

use super::{
    Finding, Kind, measure,
    scenario::{Passage, Stretch},
};
use crate::{
    element::Element,
    harmony::{Chord, PitchClass},
    instruments::InstrumentId,
    scenes::Scene,
};

/// Fails with the strongest fault of this kind, if there is one. None is the whole mix.
fn assert_has_no(kind: Kind, element: Option<Element>, passage: &Passage) {
    let is_it = |finding: &Finding| (finding.kind, finding.element) == (kind, element);
    assert_none(&passage.play(), is_it);
}

fn assert_none(stretch: &Stretch, is_it: impl Fn(&Finding) -> bool) {
    let found = measure(stretch).into_iter().filter(is_it);
    let strongest = found.max_by(|a, b| a.amount.total_cmp(&b.amount));
    let strongest = strongest.expect("something is measured");
    println!("{strongest}");
    assert!(!strongest.is_fault(), "{strongest}");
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

/// A bell in Everyday was heard to break off. Repeats out of step with this one take 10 dB from its
/// tone at 587 Hz and 4.5 dB from that at 1175 Hz. If only the bell is not tuned to them, it is 8 and
/// 9 dB, and if only they are late, 6 dB from the upper tone.
#[test]
fn an_echo_does_not_cancel_the_bell_that_it_repeats() {
    let chord = Chord::new(PitchClass::D, &[3, 7]);
    let bell = [(1.0, 4.0, 86)];
    let passage = Passage::new(Scene::Everyday, chord, 14).with(InstrumentId::Bronze, 600, bell);
    let stretch = passage.play();
    for tone in [587.3, 1174.7] {
        assert_none(&stretch, |finding| {
            let is_tone = finding
                .hertz
                .is_some_and(|hertz| (hertz / tone - 1.0).abs() < 0.01);
            is_tone && (finding.kind, finding.element) == (Kind::Cancelled, Some(Element::Bells))
        });
    }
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

/// Without a gain that makes room, the limiter takes 4 dB at once.
#[test]
fn the_master_does_not_pump_with_every_level_at_its_maximum() {
    let passage = Passage::of_everything(InstrumentId::Rubber, 1000);
    assert_has_no(Kind::Pumping, None, &passage);
}
