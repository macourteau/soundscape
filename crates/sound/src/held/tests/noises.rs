//! Noise and tuned noise.

use soundscape_engine::{
    harmony::{Chord, HarmonicPlan, PitchClass},
    instruments::{InstrumentId, Profile},
    test_sound::Recording,
};

use super::{Solo, power, range};

/// A stretch of a noise that has reached its level.
fn stretch(id: InstrumentId, profile: &Profile, brightness: f32, seconds: f32) -> Recording {
    let mut solo = Solo::with(id, profile, brightness);
    solo.press(60);
    solo.play(15.0);
    solo.play(seconds)
}

fn brown(brightness: f32) -> Recording {
    let id = InstrumentId::Brown;
    stretch(id, &id.definition().profile, brightness, 16.0)
}

/// Level per hertz in decibels, averaged over the third of an octave around a frequency.
fn density(heard: &Recording, hertz: f64) -> f64 {
    let edge = (1.0_f64 / 6.0).exp2();
    10.0 * (power(heard, hertz / edge, hertz * edge) / hertz).log10()
}

#[test]
fn brown_falls_steeply_whatever_the_brightness() {
    let slopes = [0.0, 0.5, 1.0].map(|brightness| {
        let heard = brown(brightness);
        (density(&heard, 125.0) - density(&heard, 8000.0)) / 6.0
    });
    println!("{slopes:.2?}");
    // In offices people liked noise best whose octaves get weaker by 7 to 9 dB each. That is 10 to
    // 12 dB here, where a wider octave does not count for more. The bed falls a little less, because
    // a darker bed would hide less of the room.
    assert!((7.5..9.0).contains(&slopes[1]), "{slopes:?}");
    assert!(
        slopes.iter().all(|slope| (slope - slopes[1]).abs() < 1.0),
        "{slopes:?}"
    );
}

#[test]
fn sides_of_noise_share_the_lows_but_not_the_highs() {
    let heard = brown(0.5);
    let sides = heard.left.iter().zip(&heard.right);
    let difference = Recording {
        left: sides.map(|(l, r)| l - r).collect(),
        right: Vec::new(),
    };
    let apart = |hertz| density(&difference, hertz) - density(&heard, hertz);
    println!("{:.2} {:.2} {:.2}", apart(60.0), apart(90.0), apart(6000.0));
    assert!(apart(90.0) < -6.0, "{}", apart(90.0));
    assert!(apart(6000.0) > -0.5, "{}", apart(6000.0));
}

/// How much stronger the lows are than the highs, in decibels.
fn color(heard: &Recording) -> f32 {
    (10.0 * (power(heard, 100.0, 400.0) / power(heard, 1000.0, 4000.0)).log10()) as f32
}

#[test]
fn far_wind_swells_in_color_and_hides_a_room_like_brown() {
    /// Seconds of a part.
    const PART: f32 = 2.8;
    let id = InstrumentId::FarWind;
    let mut solo = Solo::with(id, &id.definition().profile, 0.5);
    solo.press(60);
    solo.play(15.0);
    let parts: Vec<_> = (0..43).map(|_| solo.play(PART)).collect();

    let colors: Vec<_> = parts.iter().map(color).collect();
    let loudness: Vec<_> = parts.iter().map(Recording::loudness).collect();
    let fastest = colors.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    let fastest = fastest.fold(0.0, f32::max) / PART;
    // Speech is what a room most needs to hide.
    let brown = brown(0.5);
    let thinnest = [500.0, 1000.0, 2000.0].map(|hertz| {
        let levels = parts.iter().map(|part| density(part, hertz));
        levels.fold(f64::MAX, f64::min) - density(&brown, hertz)
    });
    println!(
        "color by {:.1} dB, {fastest:.2} per second, loudness by {:.1} dB, {thinnest:.1?} dB against \
         Brown",
        range(&colors),
        range(&loudness)
    );
    // Steady noise already differs by 1.2 dB from part to part.
    assert!(range(&colors) > 3.0, "{colors:?}");
    assert!(range(&loudness) < 1.5, "{loudness:?}");
    assert!(fastest < 1.0, "{colors:?}");
    assert!(thinnest.iter().all(|&level| level > -4.0), "{thinnest:?}");
}

#[test]
fn brightness_is_no_volume_control_of_noise() {
    let loudness = [0.0, 0.5, 1.0].map(|brightness| brown(brightness).loudness());
    println!("{loudness:.1?}");
    assert!(range(&loudness) < 0.5, "{loudness:?}");
}

/// Mean amplitude of the bands of some notes, given as semitones above A in several octaves.
fn level(heard: &Recording, semitones: &[u8]) -> f32 {
    let hertz = semitones
        .iter()
        .flat_map(|&semitone| [440.0, 880.0].map(|a| a * (f64::from(semitone) / 12.0).exp2()));
    // A few points in each band, because noise is uneven.
    let points = hertz.flat_map(|hertz| (-6..=6).map(move |step| hertz + f64::from(step) * 0.2));
    points.map(|hertz| heard.amplitude(hertz)).sum::<f32>() / semitones.len() as f32
}

/// Glassy, which has reached its level on a chord.
fn glassy(chord: Chord) -> Solo {
    let mut solo = Solo::new(InstrumentId::Glassy);
    solo.change_chord(HarmonicPlan { chord, ..solo.plan });
    solo.press(60);
    solo.play(12.0);
    solo
}

#[test]
fn tuned_noise_follows_the_chord_without_sliding() {
    // D with its fifth, A, then E with its fifth, B.
    let (first, second, between) = ([5, 0], [7, 2], [6, 1]);
    let mut solo = glassy(Chord::new(PitchClass::D, &[7]));
    let before = solo.play(6.0);
    let inside = level(&before, &first);
    assert!(level(&before, &second) < inside * 0.01);

    let chord = Chord::new(PitchClass::D.up(2), &[7]);
    solo.change_chord(HarmonicPlan { chord, ..solo.plan });
    let during = solo.play(1.0);
    assert!(level(&during, &first) > inside * 0.3, "no sudden end");
    let usual = before.steepest();
    assert!(before.then(during).steepest() < usual * 1.5, "no click");
    assert!(level(&solo.play(6.0), &between) < inside * 0.01, "no slide");
    solo.play(6.0);
    let after = solo.play(6.0);
    let [second, first] = [second, first].map(|chord| level(&after, &chord) / inside);
    println!("{second:.2} of the second chord, {first:.3} of the first");
    assert!(second > 0.3 && first < 0.03, "{second} {first}");
}

#[test]
fn neighbouring_notes_do_not_meet_in_the_lowest_octave() {
    // D major with its seventh, C sharp.
    let heard = glassy(Chord::new(PitchClass::D, &[4, 7, 11])).play(12.0);
    let level = |hertz: f64| {
        let points = (-6..=6).map(|step| heard.amplitude(hertz + f64::from(step) * 0.1));
        points.sum::<f32>()
    };
    // The F sharp has no neighbour.
    let [seventh, root, third] = [277.2, 293.7, 370.0].map(level);
    println!("{seventh:.4} {root:.4} {third:.4}");
    assert!(seventh.min(root) < third * 0.03, "{seventh} {root} {third}");
    for higher in [554.4, 587.3] {
        assert!(level(higher) > third * 0.3, "{higher} Hz is heard");
    }
}

#[test]
fn airy_only_hints_at_the_chord() {
    let id = InstrumentId::Airy;
    let heard = stretch(id, &id.definition().profile, 0.5, 6.0);
    let ratio = level(&heard, &[5, 0]) / level(&heard, &[2, 9]);
    println!("{ratio:.1}");
    assert!((1.5..6.0).contains(&ratio), "{ratio}");
}

#[test]
fn little_of_tuned_noise_is_left_above_two_kilohertz() {
    // Airy hisses there, but with less than this it is hardly air. Frost glares, most of all in the
    // bright scene that it is for.
    for (id, brightness, expected) in [
        (InstrumentId::Airy, 0.5, -27.0..-22.5),
        (InstrumentId::Frost, 0.8, f64::MIN..-24.0),
    ] {
        let heard = stretch(id, &id.definition().profile, brightness, 120.0);
        let share = power(&heard, 2000.0, 20_000.0) / power(&heard, 20.0, 20_000.0);
        let share = 10.0 * share.log10();
        println!("{id:?}: {share:.1} dB");
        assert!(expected.contains(&share), "{id:?}: {share} dB");
    }
}

#[test]
fn night_air_shifts_like_slow_wind_and_stays_behind_the_others() {
    /// Seconds of the parts that are compared.
    const PART: usize = 6;
    // How much stronger the lower octaves are than the upper ones, in decibels.
    let colors = |heard: &Recording| -> Vec<f64> {
        let parts = (0..120 / PART).map(|part| {
            let start = (part * PART) as f32;
            let part = heard.between(start, start + PART as f32);
            10.0 * (power(&part, 100.0, 430.0) / power(&part, 430.0, 1700.0)).log10()
        });
        parts.collect()
    };
    let range = |colors: &[f64]| {
        let mut sorted = colors.to_vec();
        sorted.sort_by(f64::total_cmp);
        sorted[sorted.len() * 9 / 10] - sorted[sorted.len() / 10]
    };
    let profile = InstrumentId::NightAir.definition().profile;
    let night_air = stretch(InstrumentId::NightAir, &profile, 0.5, 120.0);
    let mut without_gusts = profile;
    without_gusts.gusts = 0.0;
    let shifting = colors(&night_air);
    let still = colors(&stretch(InstrumentId::NightAir, &without_gusts, 0.5, 120.0));
    let steps = shifting.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    let fastest = steps.fold(0.0, f64::max) / PART as f64;
    let airy = InstrumentId::Airy;
    let airy = stretch(airy, &airy.definition().profile, 0.5, 120.0);
    let [shift, chance] = [&shifting, &still].map(|colors| range(colors));
    let quieter = airy.loudness() - night_air.loudness();
    println!(
        "{shift:.1} dB, {chance:.1} without gusts, up to {fastest:.2} dB per second, {quieter:.1} dB \
         below Airy"
    );
    assert!(shift > chance * 1.5, "{shift} {chance}");
    assert!(fastest < 2.0, "{fastest}");
    assert!(quieter > 0.5, "{quieter}");
}
