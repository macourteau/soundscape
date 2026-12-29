//! The same stretch from the graph that is to replace the engine.

use soundscape_sound::Performer;

use super::*;

/// The music at the start of the stretch, and a performer that is there too.
fn begin(manner: Manner, rate: Rate, changes: &[LoggedChange]) -> (Performer, Composition) {
    let beginning = Composition::new(5, Scene::Everyday.controls());
    let mut music = beginning.clone();
    while music.time().0 < START * SECOND {
        direct(changes, END, &mut music);
        music.write();
    }
    let from = match manner {
        Manner::AsHeard => beginning,
        Manner::FinishedPiece => music.clone(),
    };
    let direct = |music: &mut Composition| direct(changes, END, music);
    let mut performer = Performer::with_stems(from, rate, direct);
    while performer.time() < music.time() {
        performer.render_with(direct);
    }
    (performer, music)
}

/// Everything exported in this manner. Rendered once for all tests.
fn export(manner: Manner) -> &'static Memory {
    static HEARD: LazyLock<Memory> = LazyLock::new(|| render(Manner::AsHeard, Rate::CLOCK));
    static FINISHED: LazyLock<Memory> =
        LazyLock::new(|| render(Manner::FinishedPiece, Rate::CLOCK));
    match manner {
        Manner::AsHeard => &HEARD,
        Manner::FinishedPiece => &FINISHED,
    }
}

fn render(manner: Manner, rate: Rate) -> Memory {
    render_with(manner, rate, Vec::new())
}

fn render_with(manner: Manner, rate: Rate, changes: Vec<LoggedChange>) -> Memory {
    let (performer, music) = begin(manner, rate, &changes);
    let storage = Memory::default();
    let export = Export::new(performer, music, changes, END, manner, EVERYTHING, storage);
    finish(export.expect("new files"))
}

/// What a performer plays in the stretch at one place, with its latency taken off.
fn played(manner: Manner, output: fn(&Performer) -> &StereoBlock) -> Vec<f32> {
    let (mut performer, _) = begin(manner, Rate::CLOCK, &[]);
    let latency = performer.latency();
    assert!(latency > 0, "nothing to take off");
    let blocks = blocks(LENGTH) + latency.div_ceil(BLOCK);
    let mut samples = play(&mut performer, blocks, 0, output);
    samples.drain(..2 * latency);
    samples.truncate(both_channels(LENGTH));
    samples
}

fn sum_of_stems(files: &Memory) -> Vec<f32> {
    let mut sum = vec![0.0; samples(files, "mix.wav").len()];
    for name in STEMS {
        let stem = samples(files, name);
        assert_eq!(stem.len(), sum.len(), "{name}");
        sum.iter_mut().zip(stem).for_each(|(sum, s)| *sum += s);
    }
    sum
}

#[test]
fn stems_add_up_to_the_mix_before_the_master() {
    for (manner, whole) in [
        (Manner::AsHeard, 2..LENGTH - 2),
        (Manner::FinishedPiece, 0..LENGTH),
    ] {
        let range = both_channels(whole.start)..both_channels(whole.end);
        let sum = &sum_of_stems(export(manner))[range.clone()];
        let mix = &played(manner, Performer::mix)[range];
        let power = |samples: &[f32]| samples.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>();
        let apart: Vec<_> = sum.iter().zip(mix).map(|(a, b)| a - b).collect();
        let apart = 10.0 * (power(&apart) / power(mix)).log10();
        assert!(apart < -75.0, "{apart:.0} dB");
    }
}

#[test]
fn mix_is_what_is_heard_without_its_latency() {
    for (manner, whole) in [
        (Manner::AsHeard, 2..LENGTH - 2),
        (Manner::FinishedPiece, 0..LENGTH),
    ] {
        let range = both_channels(whole.start)..both_channels(whole.end);
        let mix = &samples(export(manner), "mix.wav")[range.clone()];
        assert!(peak(mix) > 0.01, "nothing to compare");
        assert_close(mix, &played(manner, Performer::output)[range], 1e-6);
    }
}

#[test]
fn files_begin_and_end_with_those_of_the_engine() {
    for hertz in [8_000, 44_100, SAMPLE_RATE] {
        let rate = Rate::new(hertz).expect("a rate in the range");
        for manner in [Manner::AsHeard, Manner::FinishedPiece] {
            let engine = export_with(at_start(rate), Vec::new(), manner, EVERYTHING);
            let graph = render(manner, rate);
            assert_eq!(graph.names(), engine.names());
            assert!(graph.file("notes.mid") == engine.file("notes.mid"));

            let stretch = 2 * LENGTH as usize * hertz as usize;
            for name in ["mix.wav"].into_iter().chain(STEMS) {
                let [graph, engine] = [&graph, &engine].map(|files| samples(files, name));
                match manner {
                    Manner::AsHeard => assert_eq!([graph.len(), engine.len()], [stretch; 2]),
                    // It ends when it has rung out, which another reverb does in its own time.
                    Manner::FinishedPiece => assert!(graph.len() > stretch, "{name} at {hertz}"),
                }
                // Their instruments and equalizers hardly differ.
                if ["mix.wav", "noise.wav", "leads.wav"].contains(&name) {
                    assert_same_moment(&graph[..stretch], &engine[..stretch], name);
                }
            }
        }
    }
}

/// Checks that two sounds which are much alike are so without moving one of them.
fn assert_same_moment(sound: &[f32], expected: &[f32], name: &str) {
    const FURTHEST: usize = 200;
    let [sound, expected] = [sound, expected].map(|samples| -> Vec<f64> {
        let left = samples.iter().step_by(2);
        left.map(|sample| f64::from(*sample)).collect()
    });
    let power = |samples: &[f64]| samples.iter().map(|s| s * s).sum::<f64>();
    let likeness = |late: usize| {
        let pairs = sound[late..].iter().zip(&expected[FURTHEST..]);
        pairs.map(|(a, b)| a * b).sum::<f64>()
    };
    let most = (0..=2 * FURTHEST).max_by(|a, b| likeness(*a).total_cmp(&likeness(*b)));
    assert_eq!(most, Some(FURTHEST), "{name}");
    let alike = likeness(FURTHEST) / (power(&sound) * power(&expected)).sqrt();
    assert!(alike > 0.9, "{name}: {alike}");
}

#[test]
fn piece_builds_up_from_silence_and_rings_out() {
    let piece = samples(export(Manner::FinishedPiece), "mix.wav");
    let ringing = &piece[both_channels(LENGTH)..];
    assert!(peak(&ringing[..both_channels(1)]) > 0.001, "no sudden end");
    let last = &ringing[ringing.len() - both_channels(3)..];
    assert!(peak(last) < 1.1e-4, "still heard at the end");
    // The limit applies only to sounds that would never end.
    assert!(ringing.len() < both_channels(180));
}

#[test]
fn sound_follows_the_changes_and_the_end_at_their_moments() {
    // At the lowest rate, the performer writes eleven blocks ahead.
    for hertz in [8_000, SAMPLE_RATE] {
        let rate = Rate::new(hertz).expect("a rate in the range");
        let (manner, changes) = (Manner::FinishedPiece, two_changes());
        let piece = render_with(manner, rate, changes.clone());
        let (performer, _) = begin(manner, rate, &changes);
        assert_directed(performer, &changes, &samples(&piece, "mix.wav"));
    }
}

#[test]
fn a_stretch_shorter_than_what_is_written_ahead_has_its_own_end() {
    // One block, and a change behind it that does not belong to it.
    let rate = Rate::new(8_000).expect("a rate in the range");
    let end = SampleTime(BLOCK as u64);
    let render = |changes: Vec<LoggedChange>| {
        let music = Composition::new(5, Scene::Everyday.controls());
        let direct = |music: &mut Composition| direct(&changes, end, music);
        let performer = Performer::resume(music.clone(), rate, direct);
        let contents = Contents {
            stems: false,
            ..EVERYTHING
        };
        let (manner, storage) = (Manner::FinishedPiece, Memory::default());
        let changes = changes.clone();
        let export = Export::new(performer, music, changes, end, manner, contents, storage);
        finish(export.expect("new files"))
    };
    let [with, without] = [vec![tempo(end.0, Tempo::MAX)], Vec::new()].map(render);
    let [with, without] = [with, without].map(|files| samples(&files, "mix.wav"));
    // Its notes end with it. Even a held one that begins there rings out within a minute.
    assert!(with.len() < 2 * 60 * 8_000);
    assert_close(&with, &without, 0.0);
}
