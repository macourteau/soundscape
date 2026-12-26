//! The tool that compares digests of two builds notices what it should, and says where it is.

// The tests of an example would only run with an entry in the manifest.
#[path = "../examples/digests/digest.rs"]
mod digest;

use std::fmt::Write;

use digest::{Comparison, Digest};
use soundscape_engine::{Engine, audio::StereoBlock, scenes::Scene};

fn of_sound(samples: [f32; 4]) -> String {
    let mut block = StereoBlock::SILENCE;
    block.left[126..].copy_from_slice(&samples[..2]);
    block.right[126..].copy_from_slice(&samples[2..]);
    let mut digest = Digest::default();
    digest.add_sound(&block);
    digest.to_string()
}

#[test]
fn digest_tells_the_smallest_difference_and_not_the_sign_of_zero() {
    let usual = [0.5, 0.25, 0.0, -0.25];
    let digest = of_sound(usual);
    assert_eq!(digest, of_sound([0.5, 0.25, -0.0, -0.25]));
    let others = [
        [0.5_f32.next_up(), 0.25, 0.0, -0.25],
        [0.5, 0.25, 0.0, (-0.25_f32).next_up()],
        // The other order, the other side, the other sign.
        [0.25, 0.5, 0.0, -0.25],
        [0.0, -0.25, 0.5, 0.25],
        [-0.5, 0.25, 0.0, -0.25],
        [-0.5, -0.25, 0.0, 0.25],
    ];
    for other in others {
        assert_ne!(digest, of_sound(other), "{other:?}");
    }
    assert_eq!(of_sound([0.0, -0.0, 0.0, -0.0]), "nothing");
    assert_ne!(of_sound([0.0, 0.0, 0.0, 1e-30]), "nothing");
}

#[test]
fn digest_tells_events_apart_by_what_and_when() {
    let mut engine = Engine::new(1, Scene::Everyday.controls());
    engine.render();
    let [first, second, ..] = engine.events() else {
        panic!("the music begins with several events");
    };
    let mut later = *first;
    later.time.0 += 1;
    let of = |events: &[_]| {
        let mut digest = Digest::default();
        digest.add_events(events);
        digest.to_string()
    };
    let digest = of(&[*first, *second]);
    assert_eq!(digest, of(&[*first, *second]));
    for other in [&[*first][..], &[*second, *first], &[later, *second], &[]] {
        assert_ne!(digest, of(other), "{other:?}");
    }
    assert_eq!(of(&[]), "nothing");
}

/// Two minutes of two pieces, in which no bell rings, with some lines replaced.
fn list(replaced: &[(&str, &str)]) -> String {
    let mut list = String::new();
    for piece in ["Deep 8000", "Glass 48000"] {
        for minute in 0..2 {
            for part in ["Events", "Bells", "Bass", "Reverb", "Mix"] {
                let place = format!("{piece} {minute} {part}");
                let usual = if part == "Bells" { "nothing" } else { "0a" };
                let other = replaced.iter().find(|(line, _)| *line == place);
                let digest = other.map_or(usual, |(_, digest)| *digest);
                writeln!(list, "{place} {digest}").expect("a text can always grow");
            }
        }
    }
    list
}

#[test]
fn comparison_names_the_first_minute_that_differs_and_all_parts_in_it() {
    let before = list(&[]);
    // The reverb differs in a piece that is listed earlier, but a minute later.
    let after = list(&[
        ("Deep 8000 1 Reverb", "0b"),
        ("Glass 48000 0 Mix", "0b"),
        ("Glass 48000 0 Bass", "0b"),
        ("Glass 48000 1 Bass", "nothing"),
    ]);
    let comparison = Comparison::new(&before, &after).expect("the same pieces");
    assert!(!comparison.is_same());
    let expected = "\
Events: the same
Sound: different
Nothing is proved about Bells: it is silent

Differs first: 0:00 to 1:00 of Glass at 48000 Hz, in Bass, Mix

Part          differs   first
Bass            2/4   from 0:00, Glass at 48000 Hz
Reverb          1/4   from 1:00, Deep at 8000 Hz
Mix             1/4   from 0:00, Glass at 48000 Hz
";
    assert_eq!(comparison.to_string(), expected);
}

#[test]
fn comparison_passes_only_the_same_music() {
    let before = list(&[]);
    let same = Comparison::new(&before, &before).expect("the same pieces");
    assert!(same.is_same());
    let expected = "\
Events: the same
Sound: the same
Nothing is proved about Bells: it is silent
";
    assert_eq!(same.to_string(), expected);

    let after = list(&[("Deep 8000 1 Events", "0b")]);
    let other = Comparison::new(&before, &after).expect("the same pieces");
    assert!(!other.is_same());
    let text = other.to_string();
    assert!(
        text.starts_with("Events: different\nSound: the same\n"),
        "{text}"
    );
}

#[test]
fn comparison_refuses_lists_of_other_pieces() {
    let list = list(&[]);
    let shorter = list.lines().skip(5).map(|line| format!("{line}\n"));
    let shorter: String = shorter.collect();
    assert!(Comparison::new(&list, &shorter).is_err());
    assert!(Comparison::new(&shorter, &list).is_err());
    assert!(Comparison::new(&list, &list.replace("Deep", "Still")).is_err());
    assert!(Comparison::new("", "").is_err());
    assert!(Comparison::new("error: no such file\n", "error: no such file\n").is_err());
}
