use super::{
    super::{AnyInstrument, Case, InstrumentId, struck::ring_time, testing::Player},
    strings::{Strings, stretch},
    *,
};
use crate::{
    audio::{Rate, SAMPLE_RATE},
    echo::ShortEcho,
    element::Element,
    harmony::{Chord, PitchClass},
    test_sound::{Recording, each, spectrum, steepest_step},
    time::Tempo,
    transport::Transport,
};

const PIANOS: [InstrumentId; 2] = [InstrumentId::FeltUpright, InstrumentId::GrandPiano];

fn chord(intervals: &[u8]) -> Chord {
    Chord::new(PitchClass::C, intervals)
}

/// A piano in a harmony of all white keys, so that every one of them keeps ringing.
fn player(id: InstrumentId) -> Player {
    let mut player = Player::new(id);
    player.music.harmony.chord = chord(&[2, 4, 5, 7, 9, 11]);
    player
}

fn note(id: InstrumentId, pitch: u8, velocity: u8, seconds: f32) -> Recording {
    let mut player = player(id);
    player.strike(pitch, velocity);
    player.play(seconds)
}

fn hertz(pitch: u8) -> f64 {
    Music::default().frequency(Pitch(pitch))
}

fn decibels(ratio: f32) -> f32 {
    20.0 * ratio.log10()
}

/// The frequency of the strongest tone within 2 % of one, and its level in decibels.
fn tone_near(heard: &Recording, hertz: f64) -> (f64, f64) {
    const LENGTH: usize = 1 << 17;
    let mut mono = heard.mono().left;
    mono.resize(LENGTH, 0.0);
    let powers = spectrum(&mono);
    let bin = f64::from(SAMPLE_RATE) / LENGTH as f64;
    let range = (hertz * 0.98 / bin) as usize..=(hertz * 1.02 / bin) as usize;
    let top = range
        .max_by(|&a, &b| powers[a].total_cmp(&powers[b]))
        .expect("the range has frequencies");
    // The top of the parabola through the three highest points.
    let [low, high, next] = [top - 1, top, top + 1].map(|bin| powers[bin].ln());
    let shift = 0.5 * (low - next) / (low - 2.0 * high + next);
    ((top as f64 + shift) * bin, 10.0 * powers[top].log10())
}

#[test]
fn partials_lie_where_those_of_real_pianos_do() {
    // Stiffness B of a Steinway B grand and a Knight upright, measured on recordings. Single
    // keys lie up to 15 % off a smooth curve, so these are not all that were measured.
    let measured = [
        (InstrumentId::GrandPiano, 60, 3.2e-4),
        (InstrumentId::GrandPiano, 67, 6.5e-4),
        (InstrumentId::GrandPiano, 72, 1.05e-3),
        (InstrumentId::GrandPiano, 79, 1.89e-3),
        (InstrumentId::FeltUpright, 65, 4.8e-4),
        (InstrumentId::FeltUpright, 69, 7.0e-4),
        (InstrumentId::FeltUpright, 79, 1.73e-3),
    ];
    each(measured, |(id, pitch, stiffness)| {
        // Later the two tones of a partial can cancel, which splits its line in two.
        let mut player = player(id);
        // An echo pulls each partial by up to half a cycle between two repeats, which are far apart
        // at this tempo.
        let tempo = Tempo::from_bpm(30);
        player.music.transport = Transport::start(tempo);
        let pull = 0.5 / player.music.short_echo.interval().seconds(tempo);
        player.strike(pitch, 110);
        let heard = player.play(0.7);
        let (main, _) = tone_near(&heard, hertz(pitch));
        for partial in 2..=5 {
            let n = f64::from(partial);
            let at = |b: f64| main * n * ((1.0 + b * n * n) / (1.0 + b)).sqrt();
            let (found, _) = tone_near(&heard, at(stiffness));
            let cents = 1200.0 * (found / at(stiffness)).log2();
            let pulled = 1200.0 * (1.0 + pull / found).log2();
            assert!(
                pulled < 1.0,
                "the pull would hide a wrong stiffness: {pulled}"
            );
            assert!(
                cents.abs() < 3.0 + pulled,
                "{id:?} {pitch}, {partial}: {cents:.1}"
            );
        }
    });
}

#[test]
fn octaves_are_tuned_by_ear() {
    for size in [0.0, 1.0] {
        assert!(stretch(69, size).abs() < 1e-6);
        let case = Case { size, ..Case::NONE };
        let strings = |key: u8| {
            let main = hertz(key) as f32 * (stretch(key, size) / 1200.0).exp2();
            (main, Strings::new(key, main, &case))
        };
        for key in 48..=79 {
            let ((low, lower), (high, upper)) = (strings(key), strings(key + 12));
            let beat = high * upper.ratio(1) - low * lower.ratio(2);
            let cents = 1200.0 * (beat / high + 1.0).log2();
            assert!(cents.abs() < 0.5, "{size} {key}: {beat} Hz, {cents} cents");
        }
        // The music stays in tune with instruments that are tuned exactly.
        for key in 55..=79 {
            let cents = stretch(key, size);
            let away = hertz(key) as f32 * cents / 1731.0;
            assert!(away.abs() < 1.0, "{size} {key}: {cents} cents, {away} Hz");
        }
    }
}

#[test]
fn note_fades_quickly_at_first_and_slowly_later() {
    each(PIANOS, |id| {
        for pitch in [60, 64, 67, 72, 76] {
            let heard = note(id, pitch, 100, 6.0);
            let level = |at: f32| {
                let part = heard.mono().between(at, at + 0.1);
                decibels(part.amplitude(hertz(pitch)))
            };
            let start = level(0.05);
            let first = (start - level(0.3)) / 0.25;
            let last = (level(3.0) - level(5.0)) / 2.0;
            println!("{id:?} {pitch}: {first:.1} dB/s, then {last:.1} dB/s");
            assert!((12.0..60.0).contains(&first), "{id:?} {pitch}: {first}");
            assert!((0.5..9.0).contains(&last), "{id:?} {pitch}: {last}");
            assert!(first > 2.5 * last, "{id:?} {pitch}: {first} {last}");
            // What a listener hears of the note's end has to be there at all.
            let after = level(3.0) - start;
            assert!((-48.0..-12.0).contains(&after), "{id:?} {pitch}: {after}");
        }
    });
}

#[test]
fn grand_piano_fades_like_a_real_one() {
    // Seconds after the strike, and level of the first partial then, compared with that after 0.06,
    // in recordings of a Steinway B. Each recording has a notch, near 1 second for the lower note
    // and near 0.6 for the other, which is left out: ours are shallow on purpose.
    let measured = [
        (
            60,
            [0.3, 0.6, 1.5, 2.0, 3.0, 4.0, 5.0],
            [-7.0, -17.0, -32.0, -30.0, -29.0, -37.0, -43.0],
        ),
        (
            72,
            [0.3, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0],
            [-12.0, -18.0, -23.0, -27.0, -34.0, -35.0, -41.0],
        ),
    ];
    for (pitch, times, levels) in measured {
        let heard = note(InstrumentId::GrandPiano, pitch, 100, 5.2).mono();
        let level = |at: f32| {
            let part = heard.between(at - 0.05, at + 0.05);
            decibels(part.amplitude(hertz(pitch)))
        };
        let ours = times.map(|at| level(at) - level(0.06));
        println!("{pitch}: {ours:.0?}, measured {levels:.0?}");
        let away = ours
            .iter()
            .zip(levels)
            .map(|(ours, real)| (ours - real).abs());
        let mean = away.sum::<f32>() / times.len() as f32;
        assert!(mean < 5.0, "{pitch}: {ours:?}");
    }
}

#[test]
fn upper_partials_of_the_grand_piano_last_as_long_as_the_note() {
    /// Decibels that the second to the seventh partial have lost after 1 and after 2 seconds, since
    /// 0.15 seconds after the strike: medians of 16 keys of a Steinway B from C4 to G5, played mf.
    const MEASURED: [[f32; 2]; 6] = [
        [12.8, 21.6],
        [14.5, 20.3],
        [15.3, 24.8],
        [16.2, 25.1],
        [17.0, 27.6],
        [17.3, 24.1],
    ];
    let keys = [60, 62, 64, 65, 67, 69, 71, 72, 74, 76, 77];
    let falls = keys.map(|key| {
        let mut player = player(InstrumentId::GrandPiano);
        player.strike(key, 100);
        let heard = player.play(2.1);
        let partials = partials(Pitch(key), &player.profile, &player.music);
        [1, 2, 3, 4, 5, 6].map(|index| {
            let level = |at: f32| {
                let part = heard.between(at - 0.05, at + 0.05);
                decibels(part.amplitude(partials[index]))
            };
            [1.0, 2.0].map(|at| level(0.15) - level(at))
        })
    });
    for (index, measured) in MEASURED.into_iter().enumerate() {
        let ours = [0, 1].map(|time| {
            let mut falls = falls.map(|partials| partials[index][time]);
            falls.sort_by(f32::total_cmp);
            falls[keys.len() / 2]
        });
        println!("{}: {ours:.1?}, measured {measured:.1?}", index + 2);
        for (ours, measured) in ours.into_iter().zip(measured) {
            assert!((ours - measured).abs() < 6.0, "{}: {ours}", index + 2);
        }
    }
}

#[test]
fn harder_strike_is_brighter_and_not_only_louder() {
    each(PIANOS, |id| {
        for pitch in [60, 67, 74] {
            let shares = [50, 90, 127].map(|velocity| {
                // The highest partials, which change the most, are gone soon.
                let heard = note(id, pitch, velocity, 0.2).mono();
                heard.share(hertz(pitch) * 4.5, 12_000.0) - heard.share(0.0, 1.2 * hertz(pitch))
            });
            println!("{id:?} {pitch}: {shares:.1?}");
            assert!(shares[1] > shares[0] + 1.0, "{id:?} {pitch}: {shares:?}");
            assert!(shares[2] > shares[1] + 1.0, "{id:?} {pitch}: {shares:?}");
            assert!(shares[2] > shares[0] + 8.0, "{id:?} {pitch}: {shares:?}");
        }
    });
}

#[test]
fn hammer_leaves_out_the_partials_that_have_a_node_under_it() {
    // At 0.12 of the length it is close to a node of the 8th and the 17th.
    let strings = Strings::new(48, 130.8, &Case::NONE);
    let levels = strings.strike(4.0, 0.0);
    let around = (levels[5] * levels[9]).abs().sqrt();
    assert!(levels[7].abs() < 0.5 * around, "{levels:?}");
    // On the other side of the node the string moves the other way.
    assert!(levels[7] > 0.0 && levels[8] < 0.0, "{levels:?}");
}

#[test]
fn every_tone_stays_on_a_single_speaker() {
    each(PIANOS, |id| {
        let width = id.definition().profile.width;
        for key in 36..=96 {
            for (index, which) in (0..PARTIALS).flat_map(|index| [(index, 0), (index, 1)]) {
                let Place { left, ahead } = place(key, index, which, width);
                // Power of both speakers next to that of their sum.
                let loss = 10.0 * (1.0 + left * left + ahead * ahead).log10();
                assert!(loss < 3.7, "{id:?} {key}, {index}: {loss} dB");
            }
        }
    });
}

#[test]
fn any_phrase_is_as_loud_on_a_single_speaker() {
    each(PIANOS, |id| {
        for phrase in 0..12 {
            let mut player = player(id);
            for step in 0..6 {
                let pitch = 60 + (choice(phrase, step, "pitch") * 20.0) as u8;
                let velocity = 60 + (choice(phrase, step, "velocity") * 60.0) as u8;
                player.strike(pitch, velocity);
                let length = 0.1 + choice(phrase, step, "length");
                let heard = player.play(length);
                let power = |samples: &[f32]| samples.iter().map(|s| s * s).sum::<f32>();
                let both = power(&heard.left).midpoint(power(&heard.right));
                let loss = 10.0 * (both / power(&heard.mono().left)).log10();
                // The slow beats of a partial are filled up by the sides, by a little.
                assert!(loss < 3.5, "{id:?} {phrase}, {step}: {loss} dB");
            }
        }
    });
}

#[test]
fn no_note_has_a_gap_on_a_single_speaker() {
    each(PIANOS, |id| {
        for pitch in 60..=79 {
            let heard = note(id, pitch, 96, 4.0);
            let mono = heard.mono().left;
            let losses = (0..40).map(|tenth| {
                let part =
                    tenth * SAMPLE_RATE as usize / 10..(tenth + 1) * SAMPLE_RATE as usize / 10;
                let power = |samples: &[f32]| samples.iter().map(|s| s * s).sum::<f32>();
                let sides = [&heard.left, &heard.right].map(|side| power(&side[part.clone()]));
                10.0 * (sides[0].midpoint(sides[1]) / power(&mono[part])).log10()
            });
            let worst = losses.fold(0.0, f32::max);
            assert!(worst < 4.0, "{id:?} {pitch}: {worst} dB");
        }
    });
}

#[test]
fn notes_and_chords_do_not_flutter() {
    let chords: [&[u8]; 9] = [
        &[60],
        &[67],
        &[72],
        &[79],
        &[60, 67],
        &[60, 64, 67],
        &[62, 65, 69, 72],
        &[60, 67, 72, 76],
        &[64, 67, 71, 74],
    ];
    each(PIANOS, |id| {
        for keys in chords {
            let mut player = player(id);
            for &key in keys {
                player.strike(key, 100);
            }
            player.play(0.3);
            let heard = player.play(3.0);
            let [tremble, flutter] = [heard.tremble(), heard.flutter()];
            let [mono, high] = [heard.mono().tremble(), heard.mono().flutter()];
            println!("{id:?} {keys:?}: {tremble:.3} {flutter:.3}, mono {mono:.3} {high:.3}");
            assert!(
                tremble.max(mono) < 0.015,
                "{id:?} {keys:?}: {tremble} {mono}"
            );
            assert!(
                flutter.max(high) < 0.03,
                "{id:?} {keys:?}: {flutter} {high}"
            );
        }
    });
}

#[test]
fn every_note_is_20_db_quieter_after_its_ring() {
    each(PIANOS, |id| {
        let ring = ring_time(&id.definition().profile);
        for pitch in [60, 67, 72, 79] {
            let mut player = player(id);
            player.strike(pitch, 100);
            let strike = player.play(0.3).peak();
            player.play(ring - 0.3);
            let fall = decibels(player.play(0.3).peak() / strike);
            println!("{id:?} {pitch}: {fall:.1} dB after {ring:.2} s");
            assert!(fall < -20.0, "{id:?} {pitch}: {fall}");
        }
    });
}

#[test]
fn damper_falls_on_a_released_note_that_leaves_the_harmony() {
    let after = |release: bool, next: &[u8]| {
        let mut player = player(InstrumentId::GrandPiano);
        player.strike(64, 100);
        player.play(0.5);
        if release {
            player.release(64);
        }
        player.play(0.5);
        player.music.harmony.chord = chord(next);
        player.play(0.5);
        player.play(0.5).peak()
    };
    let rings = after(false, &[3, 7]);
    // The pedal holds a released note while it belongs to the chord.
    assert_eq!(after(true, &[4, 7]), after(false, &[4, 7]));
    assert!(after(true, &[3, 7]) < 0.05 * rings);
}

/// Leaves only what the notes have set in motion.
fn silence_keys(player: &mut Player) {
    let AnyInstrument::Piano(piano) = &mut player.instrument else {
        unreachable!("it is a piano");
    };
    piano.voices.fill(Voice::default());
}

#[test]
fn other_strings_sound_along_and_only_those_that_fit() {
    let mut player = player(InstrumentId::GrandPiano);
    player.strike(60, 110);
    player.play(1.0);
    silence_keys(&mut player);
    let heard = player.play(1.0);
    let level = |pitch| heard.amplitude(hertz(pitch));
    // The octave takes over the second partial. The C sharp next to it has nothing to take over.
    assert!(level(72) > 10.0 * level(73), "{} {}", level(72), level(73));
    assert!(level(72) > 1e-4, "{}", level(72));
}

#[test]
fn other_strings_are_pulled_by_the_echo_like_the_keys() {
    let mut player = player(InstrumentId::GrandPiano);
    player.music.transport = Transport::start(Tempo::from_bpm(120));
    let mut furthest = 0.0_f64;
    for key in [64, 65, 67, 69, 71, 72, 74, 76, 77, 79] {
        let mut player = player.clone();
        player.strike(key, 110);
        player.play(2.0);
        silence_keys(&mut player);
        let (found, _) = tone_near(&player.play(2.0), hertz(key));
        let own = partials(Pitch(key), &player.profile, &player.music)[0];
        let cents = f64::from(stretch(key, player.profile.case.size));
        furthest = furthest.max((own - hertz(key) * (cents / 1200.0).exp2()).abs());
        println!("{key}: {found:.2} Hz for {own:.2}");
        // A string answers only to what is within a tenth of a hertz.
        assert!((found - own).abs() < 0.1, "{key}: {found} Hz for {own}");
    }
    assert!(furthest > 0.5, "the echo pulls some of them: {furthest} Hz");
}

#[test]
fn octaves_still_answer_when_the_echo_pulls_them() {
    for id in PIANOS {
        let profile = &id.definition().profile;
        for (bpm, short_echo) in [30, 60, 77, 96, 120]
            .into_iter()
            .flat_map(|bpm| [ShortEcho::Steady, ShortEcho::PingPong].map(|echo| (bpm, echo)))
        {
            let music = Music {
                transport: Transport::start(Tempo::from_bpm(bpm)),
                short_echo,
                ..Music::default()
            };
            for key in 60..=67 {
                let second = partials(Pitch(key), profile, &music)[1];
                let octave = partials(Pitch(key + 12), profile, &music)[0];
                // A string answers only to what is within a tenth of a hertz.
                let away = (second - octave).abs();
                assert!(away < 0.05, "{id:?} {key}, {bpm} {short_echo:?}: {away} Hz");
            }
        }
    }
}

#[test]
fn new_note_makes_no_click_and_takes_the_place_of_the_quietest() {
    each(PIANOS, |id| {
        let mut player = player(id);
        let mut single = 0.0_f32;
        for step in 0..30 {
            // The same key twice, then others.
            let pitch = 60 + [0, 0, 4, 7, 12, 14, 16, 17, 19, 9][step % 10];
            player.strike(pitch, 100);
            let heard = player.play(0.15);
            single = single.max(heard.between(0.0, 0.002).sharpest_bend());
        }
        let AnyInstrument::Piano(piano) = &player.instrument else {
            unreachable!("it is a piano");
        };
        let ringing = piano.voices.iter().filter(|voice| !voice.is_damped);
        assert!(ringing.count() <= RINGING);
        println!("{id:?}: {single}");
        assert!(single < 0.03, "{id:?}: {single}");
    });
}

#[test]
fn knock_does_not_click_ahead_of_a_dark_note() {
    each(PIANOS, |id| {
        for brightness in [0.0, 0.15, 0.3, 0.5, 1.0] {
            for pitch in [60, 64, 69, 74, 79] {
                let mut player = player(id);
                player.profile.brightness = brightness;
                player.strike(pitch, 90);
                let start = player.play(0.012).sharpest_bend();
                // The time in which a click would stand out.
                let contrast = start / player.play(0.027).sharpest_bend();
                println!("{id:?} {brightness} {pitch}: {contrast:.1}");
                assert!(contrast < 2.0, "{id:?} {brightness} {pitch}: {contrast}");
            }
        }
    });
}

#[test]
fn knock_comes_with_the_note_and_lasts_for_a_moment() {
    each(PIANOS, |id| {
        // Everything is added up, so what the knock adds to a note is the knock.
        let [with, without] = [1.0, 0.0].map(|share| {
            let mut player = player(id);
            player.profile.case.knock *= share;
            player.strike(72, 100);
            player.play(0.2)
        });
        let mut knock = with.clone();
        for (sample, note) in knock.left.iter_mut().zip(&without.left) {
            *sample -= note;
        }
        // The note is at half of its height after about 4 ms. A click ahead of it would be the
        // steepest part of the whole sound.
        let ahead = steepest_step(&with.left[..96]) / with.steepest();
        println!("{id:?}: {ahead:.2} of the steepest step in the first 2 ms");
        assert!(ahead < 0.35, "{id:?}: {ahead}");

        // In recordings the noise between the partials of notes above B4 falls by about 10 dB
        // from the strike to 50 ms later between 1 and 4 kHz, and by about 20 to 120 ms later.
        let highs = |at: f32| {
            let part = knock.between(at, at + 0.02);
            let power: f32 = part.left.iter().map(|sample| sample * sample).sum();
            10.0 * power.log10() + part.share(1000.0, 4000.0)
        };
        let falls = [0.05, 0.12].map(|at| highs(0.0) - highs(at));
        println!("{id:?}: the highs fall by {falls:.0?} dB");
        assert!((8.0..25.0).contains(&falls[0]), "{id:?}: {falls:?}");
        assert!((20.0..50.0).contains(&falls[1]), "{id:?}: {falls:?}");
    });
}

#[test]
fn sound_is_the_same_at_every_rate() {
    each(PIANOS, |id| {
        let levels = [22_050, 44_100, 48_000, 96_000, 192_000].map(|rate| {
            let rate = Rate::new(rate).expect("it is a common rate");
            let mut player = player(id).at_rate(rate);
            player.strike(67, 100);
            let heard = player.play(1.0);
            let samples = heard.mono().left;
            let power: f32 = samples.iter().map(|sample| sample * sample).sum();
            10.0 * (power / rate.hertz() as f32).log10()
        });
        println!("{id:?}: {levels:.2?}");
        for level in levels {
            assert!((level - levels[2]).abs() < 0.3, "{id:?}: {levels:?}");
        }
    });
}

#[test]
fn stretched_tuning_goes_with_chords_that_are_tuned_exactly() {
    let pads = InstrumentId::ALL.into_iter();
    let pads = pads.filter(|id| id.definition().element == Element::Pads && id.build().is_some());
    let echoes = [
        (60, ShortEcho::Steady),
        (60, ShortEcho::PingPong),
        (90, ShortEcho::PingPong),
        (120, ShortEcho::Steady),
    ];
    let cases = pads.flat_map(|pad| echoes.map(|echo| (pad, echo)));
    each(cases, |(pad, (bpm, short_echo))| {
        let mut held = Player::new(pad);
        for pitch in [60, 64, 67, 71] {
            held.press(pitch);
        }
        held.play(6.0);
        let chord = held.play(4.0);
        for keys in [[60, 67], [64, 71], [72, 76], [60, 72], [67, 79]] {
            // The first one has exact partials and is printed to compare.
            let [other, felt, grand] = [
                InstrumentId::FeltPiano,
                InstrumentId::FeltUpright,
                InstrumentId::GrandPiano,
            ]
            .map(|id| {
                let mut player = player(id);
                player.music.transport = Transport::start(Tempo::from_bpm(bpm));
                player.music.short_echo = short_echo;
                for key in keys {
                    player.strike(key, 100);
                }
                let mut heard = player.play(4.0);
                for (sample, pad) in heard.left.iter_mut().zip(&chord.left) {
                    *sample += pad;
                }
                let heard = heard.between(0.3, 4.0);
                [heard.tremble(), heard.flutter()]
            });
            println!("{pad:?} {bpm} {keys:?}: {other:.3?} {felt:.3?} {grand:.3?}");
            for [tremble, flutter] in [felt, grand] {
                assert!(tremble < 0.025, "{pad:?} {bpm} {keys:?}: {tremble}");
                // At 90 and 120 beats a minute, the frequencies that suit the echo can be 2 Hz
                // apart. The partials that two keys share then beat faster, by up to 0.3 dB.
                assert!(flutter < 0.04, "{pad:?} {bpm} {keys:?}: {flutter}");
            }
        }
    });
}
