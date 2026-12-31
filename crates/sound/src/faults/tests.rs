//! What the detectors find in sounds with a fault that was put there, and what they let pass.

use std::{f64::consts::TAU, sync::LazyLock};

use super::{
    Finding, Kind, faults, measure,
    scenario::{Part, Passage, Scenario, Stretch},
};
use soundscape_engine::{
    audio::SAMPLE_RATE,
    element::Element,
    event::Event,
    harmony::{Chord, HarmonicPlan, PitchClass},
    instruments::InstrumentId,
    scenes::Scene,
    test_sound::{Recording, noise},
    time::{SampleTime, seconds},
};

/// Real sound of every element.
static SOUND: LazyLock<Stretch> =
    LazyLock::new(|| Passage::of_everything(InstrumentId::Sub, 600).play());

/// Some seconds of sound, which can differ between the sides.
fn sound(seconds: f64, mut sample: impl FnMut(f64) -> [f64; 2]) -> Recording {
    let samples = (seconds * f64::from(SAMPLE_RATE)) as usize;
    let sides = (0..samples).map(|i| sample(i as f64 / f64::from(SAMPLE_RATE)));
    let (left, right) = sides
        .map(|[left, right]| (left as f32, right as f32))
        .unzip();
    Recording { left, right }
}

fn sine(hertz: f64, second: f64) -> f64 {
    (TAU * (hertz * second).fract()).sin()
}

/// A stretch in which an element has made this sound and nothing else is heard.
fn stretch(element: Element, dry: &Recording, heard: &Recording) -> Stretch {
    in_room(element, [dry, heard, heard])
}

/// The same with a reverb: without echoes, with them and with the reverb as well.
fn in_room(element: Element, [dry, echoed, heard]: [&Recording; 3]) -> Stretch {
    let part = Part {
        element,
        dry: dry.clone(),
        heard: heard.clone(),
        echoed: echoed.clone(),
        halves: None,
    };
    let doubled = |side: &[f32]| side.iter().map(|sample| sample * 2.0).collect();
    let output = Recording {
        left: doubled(&heard.left),
        right: doubled(&heard.right),
    };
    Stretch::of(part, heard.clone(), output)
}

fn alone(element: Element, heard: &Recording) -> Stretch {
    stretch(element, heard, heard)
}

/// The strongest finding of a kind.
fn most(kind: Kind, stretch: &Stretch) -> Finding {
    let found = measure(stretch)
        .into_iter()
        .filter(|finding| finding.kind == kind);
    let most = found.max_by(|a, b| a.amount.total_cmp(&b.amount));
    let most = most.expect("something is measured");
    println!("{most}");
    most
}

fn assert_flags(kind: Kind, stretch: &Stretch, hertz: Option<f64>) {
    let most = most(kind, stretch);
    assert!(most.is_fault(), "missed: {most}");
    if let Some(hertz) = hertz {
        let heard = most.hertz.expect("a frequency");
        assert!((heard / hertz - 1.0).abs() < 0.02, "{most}");
    }
}

fn assert_passes(kind: Kind, stretch: &Stretch) {
    let most = most(kind, stretch);
    assert!(!most.is_fault(), "false alarm: {most}");
}

#[test]
fn beating_and_noisy_tones_trill_and_slow_or_single_moves_do_not() {
    let both = |sample: f64| [sample; 2];
    let of = |sample: &dyn Fn(f64) -> f64| {
        alone(
            Element::Pads,
            &sound(10.0, |second| both(0.1 * sample(second))),
        )
    };
    // The fifth harmonic of D and the second of F sharp.
    let pair = |share: f64| of(&move |s| sine(734.2, s) + share * sine(740.0, s));
    assert_flags(Kind::Trill, &pair(0.2), Some(734.2));
    assert_passes(Kind::Trill, &pair(0.1));
    let found = most(Kind::Trill, &pair(0.5));
    assert!((found.rate.expect("a rate") - 5.8).abs() < 0.5, "{found}");

    // A detuned pair, a swell and quarter notes at the highest tempo.
    assert_passes(Kind::Trill, &of(&|s| sine(440.0, s) + sine(441.5, s)));
    assert_passes(Kind::Trill, &of(&|s| sine(440.0, s) * (s / 10.0)));
    let strokes = |s: f64| sine(440.0, s) * (-3.0 * (s % 0.5)).exp() * (200.0 * (s % 0.5)).min(1.0);
    assert_passes(Kind::Trill, &of(&strokes));

    // A C that has died away, between harmonics of an F. The two waver there 87 times a second.
    let gone = |s: f64| (7.0 - 5.0 * s).clamp(0.0, 1.0) * sine(130.8, s);
    let bass = |s: f64| gone(s) + sine(87.3, s) + 0.3 * sine(174.6, s);
    assert_passes(Kind::Trill, &of(&bass));

    // Noise around a tone, as far away as it still belongs to it.
    let hiss = Recording::of(noise(1.0, 10.0));
    let around = |share: f64| {
        let mut slow = 0.0;
        let mut samples = hiss.left.iter();
        sound(9.9, |second| {
            // Slower than about 10 Hz.
            let next = f64::from(*samples.next().expect("more noise"));
            slow += (next - slow) * 0.0013;
            both(0.1 * sine(587.3, second) * (1.0 + share * 40.0 * slow))
        })
    };
    assert_flags(
        Kind::Trill,
        &alone(Element::TunedNoise, &around(1.0)),
        Some(587.3),
    );
    assert_passes(Kind::Trill, &alone(Element::TunedNoise, &around(0.1)));

    // The breath of a flute, 14 dB below its tone in 50 Hz, wavers by itself. It does not hide a beat.
    let breathy = |share: f64, air: f64| {
        let [mut slow, mut turned] = [0.0; 2];
        let mut samples = hiss.left.iter().zip(&hiss.right);
        sound(9.9, |s| {
            let (&next, &other) = samples.next().expect("more noise");
            slow += (f64::from(next) - slow) * 0.0033;
            turned += (f64::from(other) - turned) * 0.0033;
            let breath = slow * sine(734.2, s) + turned * sine(734.2, s + 0.25 / 734.2);
            both(0.1 * (sine(734.2, s) + share * sine(740.0, s) + air * breath))
        })
    };
    assert_passes(Kind::Trill, &alone(Element::Pads, &breathy(0.0, 6.0)));
    assert_flags(
        Kind::Trill,
        &alone(Element::Pads, &breathy(0.6, 6.0)),
        Some(734.2),
    );
    // The tones of tuned noise may be mostly breath.
    assert_passes(
        Kind::Trill,
        &alone(Element::TunedNoise, &breathy(0.0, 40.0)),
    );
}

#[test]
fn tones_a_semitone_or_less_apart_trill_and_tones_farther_apart_are_two() {
    let pair = |[tone, other]: [f64; 2], share: f64| {
        let heard = sound(10.0, |s| {
            [0.1 * (sine(tone, s) + share * sine(other, s)); 2]
        });
        alone(Element::Pads, &heard)
    };
    // The octaves of D, and the seventh harmonic of E below them.
    let seventh = pair([1174.7, 1153.7], 0.3);
    assert_flags(Kind::Trill, &seventh, Some(1174.7));
    let found = most(Kind::Trill, &seventh);
    assert!((found.rate.expect("a rate") - 21.0).abs() < 0.5, "{found}");
    assert!((found.amount - 0.3).abs() < 0.03, "{found}");
    // C sharp and D in the middle range.
    assert_flags(Kind::Trill, &pair([277.2, 293.7], 0.3), Some(277.2));

    // D and E in the low range, D and E flat above it, and a faint seventh.
    assert_passes(Kind::Trill, &pair([146.8, 164.8], 0.5));
    assert_passes(Kind::Trill, &pair([587.3, 622.3], 0.5));
    assert_passes(Kind::Trill, &pair([1174.7, 1153.7], 0.08));
}

#[test]
fn an_echo_or_a_room_that_cancels_its_note_is_found() {
    // A bell that rings for seconds, and its repeat after half a second.
    let bell = |second: f64| {
        let ringing = if second < 0.0 {
            0.0
        } else {
            (-second).exp() * (second * 200.0).min(1.0)
        };
        0.1 * ringing * sine(1000.0, second)
    };
    let dry = sound(8.0, |second| [bell(second - 2.0); 2]);
    // Half a cycle apart, a quarter apart and in step.
    let with_echo = |late: f64| {
        let heard = sound(8.0, |s| {
            [bell(s - 2.0) + 0.45 * bell(s - 2.5 - late / 1000.0); 2]
        });
        stretch(Element::Bells, &dry, &heard)
    };
    let cancelled = with_echo(0.5);
    assert_flags(Kind::Cancelled, &cancelled, Some(1000.0));
    assert!((most(Kind::Cancelled, &cancelled).at - 2.5).abs() < 0.15);
    assert_passes(Kind::Cancelled, &with_echo(0.25));
    assert_passes(Kind::Cancelled, &with_echo(0.0));
    // The bell itself falls by 9 dB a second.
    assert_passes(Kind::Dropped, &cancelled);

    // A reverb that takes 0.8 of the bell from both ears, or from one.
    let with_room = |shares: [f64; 2]| {
        let heard = sound(8.0, |s| {
            let arrived = ((s - 3.0) * 50.0).clamp(0.0, 1.0);
            shares.map(|share| bell(s - 2.0) * (1.0 - share * arrived))
        });
        in_room(Element::Bells, [&dry, &dry, &heard])
    };
    assert_flags(Kind::CancelledInRoom, &with_room([0.8; 2]), Some(1000.0));
    assert_passes(Kind::CancelledInRoom, &with_room([0.8, 0.0]));
    assert_passes(Kind::Cancelled, &with_room([0.8; 2]));
}

#[test]
fn a_tone_that_breaks_off_is_found() {
    let held = |level: &dyn Fn(f64) -> f64| {
        alone(
            Element::Pads,
            &sound(8.0, |s| [0.1 * level(s) * sine(440.0, s); 2]),
        )
    };
    let falls = |by: f64, seconds: f64| {
        held(&move |s| 1.0 - (1.0 - by) * ((s - 4.0) / seconds).clamp(0.0, 1.0))
    };
    assert_flags(Kind::Dropped, &falls(0.2, 0.05), Some(440.0));
    assert_passes(Kind::Dropped, &falls(0.2, 2.0));
    // Two tones that beat, slowly.
    assert_passes(Kind::Dropped, &held(&|s| (TAU * 0.25 * s).cos()));
}

#[test]
fn a_piano_may_be_damped_when_the_chord_changes() {
    // With F and without it. Both have the G that rings beside it.
    let [with, without] = [5, 4].map(|other| Chord::new(PitchClass::C, &[other, 7]));
    let notes = [(1.0, 1.5, 65), (1.6, 2.0, 67)];
    let change_to = |chord| {
        let end = SampleTime(seconds(8));
        let controls = Scene::Everyday.controls();
        let plan = HarmonicPlan {
            key: controls.key,
            mode: controls.mode,
            chord,
            chord_ends: end,
            next: chord,
            next_ends: end,
        };
        Passage::new(Scene::Everyday, with, 8)
            .with(InstrumentId::FeltUpright, 600, notes)
            .and(4.0, Event::Harmony(plan))
            .play()
    };
    assert_passes(Kind::Dropped, &change_to(without));

    // The same fall where the note stays in the harmony.
    let mut broken = change_to(with);
    assert_passes(Kind::Dropped, &broken);
    let Recording { left, right } = &mut broken.parts[0].dry;
    for side in [left, right] {
        let end = 4 * SAMPLE_RATE as usize;
        side[end..].iter_mut().for_each(|sample| *sample *= 0.2);
    }
    assert_flags(Kind::Dropped, &broken, None);
}

#[test]
fn notes_that_pile_up_are_found() {
    use super::overlap::overlap;
    // The second note begins at 4 seconds, and the first one ends then, slowly or quickly.
    let first = |release: f64| {
        move |s: f64| [0.1 * (1.0 - ((s - 4.0) / release).clamp(0.0, 1.0)) * sine(55.0, s); 2]
    };
    let second =
        |pitch: f64| move |s: f64| [0.1 * ((s - 4.0) / 0.3).clamp(0.0, 1.0) * sine(pitch, s); 2];
    let amount = |release: f64, pitch: f64| {
        let (first, second) = (first(release), second(pitch));
        let halves = [sound(8.0, first), sound(8.0, second)];
        let all = sound(8.0, |s| [first(s)[0] + second(s)[0]; 2]);
        let found = overlap(&all, &halves, 4.0, 8.0).expect("time before it");
        println!("{release} s, {pitch} Hz: {found:?}");
        found.excess.min(found.rise - 1.0)
    };
    let limit = Kind::Overlap.limit();
    assert!(amount(3.0, 55.0) > limit);
    assert!(amount(0.3, 73.4) < limit);

    // A repeated note that takes over in step, from one that has sunk to 0.6 of its strength. It
    // rises by 4 dB, as every note does by itself.
    let at = |s: f64| ((s - 4.0) / 0.3).clamp(0.0, 1.0);
    let leaving = |s: f64| [0.06 * (1.0 - at(s)) * sine(55.0, s); 2];
    let coming = |s: f64| [0.1 * at(s) * sine(55.0, s); 2];
    let both = sound(8.0, |s| [leaving(s)[0] + coming(s)[0]; 2]);
    let halves = [sound(8.0, leaving), sound(8.0, coming)];
    let found = overlap(&both, &halves, 4.0, 8.0).expect("time before it");
    assert!(
        found.rise > 4.0 && found.excess < 0.5,
        "a single note does the same: {found:?}"
    );

    // A note that has 1.4 times its own strength among the others, long after the one before.
    let gone = sound(8.0, |s| {
        [0.1 * (3.0 - s).clamp(0.0, 1.0) * sine(55.0, s); 2]
    });
    let louder = sound(8.0, |s| [1.4 * coming(s)[0]; 2]);
    let halves = [gone, sound(8.0, coming)];
    let found = overlap(&louder, &halves, 4.0, 8.0).expect("time before it");
    assert!(found.excess < 0.5, "nothing else is heard: {found:?}");

    // A drone that takes 3 seconds to rise where another one leaves.
    let slowly = |s: f64| ((s - 4.0) / 3.0).clamp(0.0, 1.0);
    let leaving = |s: f64| [0.05 * (1.0 - slowly(s)) * sine(110.0, s); 2];
    let coming = |s: f64| [0.1 * slowly(s) * sine(110.0, s); 2];
    let both = sound(8.0, |s| [leaving(s)[0] + coming(s)[0]; 2]);
    let halves = [sound(8.0, leaving), sound(8.0, coming)];
    let found = overlap(&both, &halves, 4.0, 8.0).expect("time before it");
    assert!(found.excess < 0.5, "it only rises: {found:?}");
    // If it is not heard for that long, nobody knows how loud it is by itself.
    let cut = |heard: &Recording| heard.samples(0..6 * SAMPLE_RATE as usize);
    let (both, halves) = (cut(&both), halves.each_ref().map(cut));
    assert!(overlap(&both, &halves, 4.0, f64::MAX).is_none());
    assert!(overlap(&both, &halves, 4.0, 5.0).is_some());
}

#[test]
fn a_limiter_that_ducks_is_found() {
    // It doubles the mix, goes down at once and comes back within a second or so.
    let limited = |ceiling: f32| {
        let mut stretch = alone(Element::Drone, &SOUND.mix);
        let Recording { left, right } = &mut stretch.output;
        let mut gain = 1.0_f32;
        for (left, right) in left.iter_mut().zip(right) {
            let most = ceiling / left.abs().max(right.abs()).max(ceiling);
            gain = most.min(gain + (1.0 - gain) / SAMPLE_RATE as f32);
            (*left, *right) = (*left * gain, *right * gain);
        }
        stretch
    };
    assert_passes(Kind::Pumping, &limited(1.0));
    let peak = 2.0 * SOUND.mix.peak();
    assert_flags(Kind::Pumping, &limited(peak / 3.0), None);
    // A gain that sinks by 3 dB in a second is how a mix is held together.
    let mut slow = alone(Element::Drone, &SOUND.mix);
    let sinking = |at: usize| 1.0 - 0.3 * (0.5 - 0.5 * (at as f32 / 48_000.0 * 3.0).cos());
    for side in [&mut slow.output.left, &mut slow.output.right] {
        side.iter_mut()
            .enumerate()
            .for_each(|(at, sample)| *sample *= sinking(at));
    }
    assert_passes(Kind::Pumping, &slow);
}

#[test]
fn a_cut_or_a_step_in_real_sound_is_a_click() {
    for part in &SOUND.parts {
        if !matches!(part.element, Element::Drone | Element::Pads | Element::Bass) {
            continue;
        }
        assert_passes(Kind::Click, &alone(part.element, &part.dry));
        // It breaks off at its highest point.
        let mut cut = part.dry.clone();
        let peak = cut.left.iter().enumerate();
        let peak = peak.max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
        let (at, _) = peak.expect("a sound");
        cut.left[at + 1..].fill(0.0);
        assert_flags(Kind::Click, &alone(part.element, &cut), None);
    }
    // A step of -54 dB in a tone of -20 dB.
    let stepped = |step: f64| {
        let step = move |s: f64| if s > 4.0 { step } else { 0.0 };
        alone(
            Element::Bass,
            &sound(8.0, |s| [0.1 * sine(80.0, s) + step(s); 2]),
        )
    };
    assert_flags(Kind::Click, &stepped(0.002), None);
    assert_passes(Kind::Click, &stepped(0.0));
}

#[test]
fn sound_that_only_two_speakers_have_is_found() {
    for part in &SOUND.parts {
        if part.heard.peak() < 0.01 {
            continue;
        }
        assert_passes(Kind::OctaveLostInMono, &alone(part.element, &part.heard));
        // The usual mistake: one side upside down.
        let mut opposite = part.heard.clone();
        opposite
            .right
            .iter_mut()
            .for_each(|sample| *sample = -*sample);
        if matches!(part.element, Element::Drone | Element::Bass) {
            assert_flags(
                Kind::OctaveLostInMono,
                &alone(part.element, &opposite),
                None,
            );
        }
        // Each tone of a drone sways between the sides, which leaves something of it.
        if part.element == Element::Bass {
            assert_flags(Kind::ToneLostInMono, &alone(part.element, &opposite), None);
        }
    }
    // A single tone among others.
    let second = |sign: f64| {
        alone(
            Element::Pads,
            &sound(10.0, |s| {
                let (tone, other) = (0.1 * sine(220.0, s), 0.05 * sine(440.0, s));
                [tone + other, tone + sign * other]
            }),
        )
    };
    assert_flags(Kind::ToneLostInMono, &second(-1.0), Some(440.0));
    assert_passes(Kind::ToneLostInMono, &second(1.0));

    // Bells whose sides are opposite, and one stroke, which can be so by chance in a reverb.
    let strokes = |count: f64| {
        let heard = sound(12.0, |s| {
            let since = if s < 2.0 * count {
                s % 2.0
            } else {
                s - 2.0 * (count - 1.0)
            };
            let tone = 0.1 * (-3.0 * since).exp() * sine(880.0, s);
            [tone, -0.5 * tone]
        });
        alone(Element::Bells, &heard)
    };
    assert_flags(Kind::OctaveLostInMono, &strokes(6.0), None);
    let one = measure(&strokes(1.0));
    assert!(one.iter().all(|found| found.kind != Kind::OctaveLostInMono));
}

#[test]
fn a_tone_that_pulses_only_on_one_speaker_is_found() {
    // Each side is steady.
    let apart = |hertz: f64| {
        alone(
            Element::Pads,
            &sound(16.0, |s| {
                [0.1 * sine(440.0, s), 0.1 * sine(440.0 + hertz, s)]
            }),
        )
    };
    assert_flags(Kind::PulsesInMono, &apart(0.5), Some(440.0));
    assert_passes(Kind::PulsesInMono, &apart(0.0));
    // Both sides swell in the same way.
    let swelling = sound(16.0, |s| {
        [0.1 * sine(440.0, s) * (1.0 + 0.8 * sine(0.7, s)); 2]
    });
    assert_passes(Kind::PulsesInMono, &alone(Element::Pads, &swelling));
    // Noise that has nothing in common between the sides is normal.
    let mut hiss = Recording::of(noise(0.3, 12.0));
    hiss.right.rotate_left(48_000);
    assert_passes(Kind::OctaveLostInMono, &alone(Element::Noise, &hiss));
}

#[test]
fn swells_strokes_and_attacks_are_not_faults() {
    let notes = |stretch: &Stretch, element| stretch.onsets(element).len();
    let rhythm = Scenario::new(Scene::Pulse, 6, 500, 20).play();
    assert!(notes(&rhythm, Element::Bass) > 10);
    let is_stroke =
        |event: &Event| matches!(event, Event::NoteOn(note) if note.element == Element::Percussion);
    assert!(
        rhythm
            .events
            .iter()
            .filter(|timed| is_stroke(&timed.event))
            .count()
            > 10
    );
    let slow = Scenario::new(Scene::Still, 3, 1040, 20).play();
    assert_eq!(
        [Element::Pads, Element::Drone].map(|element| notes(&slow, element)),
        [1, 1]
    );
    for healthy in [rhythm, slow] {
        let found = faults(&healthy);
        assert!(found.is_empty(), "{found:?}");
    }
}
