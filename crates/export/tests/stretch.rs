//! Exports a stretch in both manners and compares the files with what the engine plays.

mod common;
#[path = "stretch/graph.rs"]
mod graph;

use std::{collections::BTreeMap, fs, path::Path, sync::LazyLock};

use common::{
    memory::Memory,
    score::{Entry, Score},
    tools,
};
use soundscape_engine::{
    Composition, Engine, Player,
    audio::{BLOCK, Rate, SAMPLE_RATE, StereoBlock},
    element::Element,
    event::Event,
    scenes::{ControlChange, Scene},
    time::{SampleTime, Tempo},
};
use soundscape_export::{Contents, Export, Manner, direct};
use soundscape_session::LoggedChange;

const SECOND: u64 = SAMPLE_RATE as u64;

/// Start and length of the stretch, in seconds. Notes sound across both of its ends.
const START: u64 = 10;
const LENGTH: u64 = 12;
const END: SampleTime = SampleTime((START + LENGTH) * SECOND);

const STEMS: [&str; 12] = [
    "noise.wav",
    "tuned-noise.wav",
    "drone.wav",
    "pads.wav",
    "bass.wav",
    "bells.wav",
    "leads.wav",
    "percussion.wav",
    "reverb.wav",
    "echo.wav",
    "ping-pong-echo.wav",
    "long-echo.wav",
];

const EVERYTHING: Contents = Contents {
    mix: true,
    stems: true,
    midi: true,
};

/// An engine at the start of the stretch.
fn at_start(rate: Rate) -> Engine {
    let mut engine = Engine::at_rate(5, Scene::Everyday.controls(), rate);
    while engine.time().0 < START * SECOND {
        engine.render();
    }
    engine
}

/// The same at the usual rate.
fn usual() -> Engine {
    static USUAL: LazyLock<Engine> = LazyLock::new(|| at_start(Rate::CLOCK));
    USUAL.clone()
}

/// Everything exported in this manner. Rendered once for all tests.
fn export(manner: Manner) -> &'static Memory {
    static HEARD: LazyLock<Memory> = LazyLock::new(|| render(Manner::AsHeard));
    static FINISHED: LazyLock<Memory> = LazyLock::new(|| render(Manner::FinishedPiece));
    match manner {
        Manner::AsHeard => &HEARD,
        Manner::FinishedPiece => &FINISHED,
    }
}

fn render(manner: Manner) -> Memory {
    export_with(usual(), Vec::new(), manner, EVERYTHING)
}

/// Exports the stretch while these changes happen.
fn export_with(
    engine: Engine,
    changes: Vec<LoggedChange>,
    manner: Manner,
    contents: Contents,
) -> Memory {
    finish(started(engine, changes, END, manner, contents))
}

/// An export that begins where the engine is.
fn started(
    engine: Engine,
    changes: Vec<LoggedChange>,
    end: SampleTime,
    manner: Manner,
    contents: Contents,
) -> Export<Engine, Memory> {
    let music = engine.composition().clone();
    let engine = match manner {
        Manner::AsHeard => engine,
        Manner::FinishedPiece => engine.from_silence(),
    };
    let storage = Memory::default();
    let export = Export::new(engine, music, changes, end, manner, contents, storage);
    export.expect("new files")
}

fn finish(mut export: Export<impl Player, Memory>) -> Memory {
    while !export.is_done() {
        export.render().expect("a written block");
    }
    let finished = export.finish().expect("finished files");
    assert_eq!(finished.faults, [""; 0]);
    finished.storage
}

/// The samples of a file, left and right alternating.
fn samples(files: &Memory, name: &str) -> Vec<f32> {
    let bytes = files.file(name);
    let reader = hound::WavReader::new(&*bytes).expect("a WAV file");
    let samples = reader.into_samples::<i32>();
    samples
        .map(|sample| sample.expect("a sample") as f32 / 8_388_608.0)
        .collect()
}

/// Plays `blocks` blocks and collects one kind of output, left and right alternating. The output
/// is late by `latency` samples.
fn play<P: Player>(
    player: &mut P,
    blocks: usize,
    latency: usize,
    output: impl Fn(&P) -> &StereoBlock,
) -> Vec<f32> {
    let mut samples = Vec::new();
    for _ in 0..latency / BLOCK {
        player.render_with(|_| {});
    }
    for _ in 0..blocks {
        player.render_with(|_| {});
        let block = output(player);
        let frames = block.left.iter().zip(&block.right);
        samples.extend(frames.flat_map(|(left, right)| [*left, *right]));
    }
    samples
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, s| peak.max(s.abs()))
}

fn assert_close(actual: &[f32], expected: &[f32], tolerance: f32) {
    assert_eq!(actual.len(), expected.len());
    let difference = actual.iter().zip(expected).map(|(a, b)| a - b);
    let largest = peak(&difference.collect::<Vec<_>>());
    assert!(largest <= tolerance, "samples differ by {largest}");
}

/// Samples of both channels in this many seconds.
const fn both_channels(seconds: u64) -> usize {
    (seconds * 2 * SECOND) as usize
}

/// Blocks in this many seconds.
const fn blocks(seconds: u64) -> usize {
    seconds as usize * SECOND as usize / BLOCK
}

#[test]
fn stems_add_up_to_the_mix_before_the_master() {
    for manner in [Manner::AsHeard, Manner::FinishedPiece] {
        // The engine to compare with, and the seconds in which no fade applies.
        let (mut engine, whole) = match manner {
            Manner::AsHeard => (usual(), 2..LENGTH - 2),
            Manner::FinishedPiece => (usual().from_silence(), 0..LENGTH),
        };
        let files = export(manner);
        let mut sum = vec![0.0; samples(files, "mix.wav").len()];
        for name in STEMS {
            let stem = samples(files, name);
            assert_eq!(stem.len(), sum.len(), "{name}");
            sum.iter_mut().zip(stem).for_each(|(sum, s)| *sum += s);
        }
        let latency = engine.mix_latency();
        let mix = play(&mut engine, blocks(LENGTH), latency, Engine::mix);
        let range = both_channels(whole.start)..both_channels(whole.end);
        assert!(peak(&mix[range.clone()]) > 0.01, "nothing to compare");
        assert_close(&sum[range.clone()], &mix[range], 3e-6);
    }
}

#[test]
fn mix_lines_up_with_the_stems() {
    for manner in [Manner::AsHeard, Manner::FinishedPiece] {
        assert_lined_up(export(manner));
    }
}

fn assert_lined_up(files: &Memory) {
    let mix = samples(files, "mix.wav");
    let mut sum = vec![0.0; mix.len()];
    for name in STEMS {
        let stem = samples(files, name);
        assert_eq!(stem.len(), sum.len(), "{name}");
        sum.iter_mut().zip(stem).for_each(|(sum, s)| *sum += s);
    }
    // At normal levels the master only makes the mix 6 dB louder, so only a shift could cause a
    // difference.
    let expected: Vec<_> = sum.iter().map(|sample| 2.0 * sample).collect();
    assert_close(&mix, &expected, peak(&expected) * 0.01);
}

#[test]
fn stretch_as_heard_is_what_played_with_a_fade_at_each_end() {
    let heard = samples(export(Manner::AsHeard), "mix.wav");
    let mut engine = usual();
    let latency = engine.output_latency();
    let played = play(&mut engine, blocks(LENGTH), latency, Engine::output);
    let middle = both_channels(2)..both_channels(LENGTH - 2);
    assert_close(&heard[middle.clone()], &played[middle], 1e-6);
    let quarter = both_channels(1) / 2;
    for (heard, played) in [
        (&heard[..quarter], &played[..quarter]),
        (
            &heard[heard.len() - quarter..],
            &played[played.len() - quarter..],
        ),
    ] {
        assert!(peak(heard) < peak(played) * 0.2);
    }
}

#[test]
fn finished_piece_builds_up_from_silence_and_rings_out() {
    let piece = samples(export(Manner::FinishedPiece), "mix.wav");
    let mut engine = usual().from_silence();
    let latency = engine.output_latency();
    let played = play(&mut engine, blocks(LENGTH), latency, Engine::output);
    let (stretch, ringing) = piece.split_at(played.len());
    assert_close(stretch, &played, 1e-6);
    assert!(peak(&ringing[..both_channels(1)]) > 0.001, "no sudden end");
    let last = &ringing[ringing.len() - both_channels(3)..];
    assert!(peak(last) < 1.1e-4, "still heard at the end");
    // The limit applies only to sounds that would never end.
    assert!(ringing.len() < both_channels(180));
}

#[test]
fn control_changes_belong_to_the_stretch_only() {
    let contents = Contents {
        mix: false,
        stems: false,
        midi: true,
    };
    let notes = |at: Option<u64>| {
        let changes = at.map(|at| tempo(at, Tempo::MAX)).into_iter().collect();
        export_with(usual(), changes, Manner::FinishedPiece, contents).file("notes.mid")
    };
    let (block, end) = (BLOCK as u64, (START + LENGTH) * SECOND);
    let unchanged = notes(None);
    // A change that has begun by the last block is in the file, and a later one is not.
    assert_ne!(notes(Some(START * SECOND)), unchanged);
    assert_ne!(notes(Some(end - block)), unchanged);
    assert_eq!(notes(Some(end)), unchanged);
}

/// A change of tempo, which is heard in when notes begin.
fn tempo(at: u64, tempo: Tempo) -> LoggedChange {
    LoggedChange {
        time: SampleTime(at),
        change: ControlChange::Tempo(tempo).into(),
    }
}

/// At the first moment of the stretch, and within it.
fn two_changes() -> Vec<LoggedChange> {
    let start = START * SECOND;
    vec![
        tempo(start, Tempo::MAX),
        tempo(start + 5 * SECOND, Tempo::MIN),
    ]
}

/// Checks that a finished piece sounds like a player that gets these changes, and the end, at their
/// moments. The player begins at the start of the stretch.
fn assert_directed(mut player: impl Player, changes: &[LoggedChange], piece: &[f32]) {
    let mut expected: Vec<f32> = Vec::new();
    let late = 2 * player.output_latency();
    while expected.len() < piece.len() + late {
        player.render_with(|music| direct(changes, END, music));
        let block = player.output();
        let frames = block.left.iter().zip(&block.right);
        expected.extend(frames.flat_map(|(left, right)| [*left, *right]));
    }
    // Without the last seconds, in which the file fades out.
    let heard = piece.len() - 2 * 2 * player.rate().hertz() as usize;
    assert_close(&piece[..heard], &expected[late..][..heard], 1e-6);
}

#[test]
fn sound_follows_the_changes_and_the_end_at_their_moments() {
    let changes = two_changes();
    let piece = export_with(usual(), changes.clone(), Manner::FinishedPiece, EVERYTHING);
    assert_directed(
        usual().from_silence(),
        &changes,
        &samples(&piece, "mix.wav"),
    );
}

#[test]
fn end_is_rounded_up_to_a_whole_block() {
    let contents = Contents {
        mix: true,
        stems: false,
        midi: false,
    };
    let (engine, end) = (usual(), SampleTime(START * SECOND + 1));
    let export = started(engine, Vec::new(), end, Manner::AsHeard, contents);
    let storage = finish(export);
    assert_eq!(storage.names(), ["mix.wav"]);
    assert_eq!(samples(&storage, "mix.wav").len(), 2 * BLOCK);
}

/// A note as (track, key, start, end), in seconds from the start of the stretch.
type PlainNote = (String, u8, f64, f64);

/// The notes the engine plays in the stretch, cut off at both ends, and how many of them were
/// already sounding or go on after it.
fn played_notes(manner: Manner) -> (Vec<PlainNote>, usize, usize) {
    let mut engine = usual();
    let start = engine.time();
    let opening = engine.playing().events(start).into_iter();
    let mut events: Vec<_> = opening.map(|timed| (0, timed.event)).collect();
    let is_short = |e| matches!(e, Element::Bells | Element::Leads | Element::Percussion);
    if manner == Manner::FinishedPiece {
        events.retain(|(_, e)| !matches!(e, Event::NoteOn(note) if is_short(note.element)));
    }
    let earlier = events.len();
    for _ in 0..blocks(LENGTH) {
        engine.render();
        let timed = engine.events().iter();
        events.extend(timed.map(|timed| (timed.time - start, timed.event)));
    }

    let mut crossing = (0, 0);
    let mut notes = Vec::new();
    for (index, (from, event)) in events.iter().enumerate() {
        let Event::NoteOn(note) = event else { continue };
        if matches!(note.element, Element::Noise | Element::TunedNoise) {
            continue;
        }
        // The same key struck again ends a note too.
        let end = events[index + 1..].iter().find(|(_, later)| match later {
            Event::NoteOff { id, .. } => *id == note.id,
            Event::NoteOn(other) => (other.element, other.pitch) == (note.element, note.pitch),
            _ => false,
        });
        crossing.0 += usize::from(index < earlier);
        crossing.1 += usize::from(end.is_none());
        let end = end.map_or(LENGTH * SECOND, |(time, _)| *time);
        let [from, end] = [*from, end].map(|time| time as f64 / SECOND as f64);
        let track = format!("{:?}", note.element).to_lowercase();
        notes.push((track, note.pitch.0, from, end));
    }
    (notes, crossing.0, crossing.1)
}

#[test]
fn midi_holds_the_notes_of_the_stretch_cut_at_both_ends() {
    for manner in [Manner::AsHeard, Manner::FinishedPiece] {
        let files = export(manner);
        let score = Score::read(&files.file("notes.mid"));
        let (played, before, after) = played_notes(manner);
        assert!(before > 0 && after > 0, "no note crosses an end");

        let mut expected: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (track, key, start, end) in played {
            // Notes too short for one tick may be missing.
            if end - start > 0.003 {
                expected.entry(track).or_default().push((key, start, end));
            }
        }
        for (track, notes) in &score.tracks {
            let mut expected = expected.remove(track).unwrap_or_default();
            expected.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            let mut notes: Vec<_> = notes.iter().map(|n| (n.key, n.start, n.end)).collect();
            notes.retain(|(_, start, end)| end - start > 0.003);
            notes.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            assert_eq!(notes.len(), expected.len(), "{track}");
            for (note, expected) in notes.iter().zip(&expected) {
                assert_eq!(note.0, expected.0, "{track}");
                assert!((note.1 - expected.1).abs() < 0.0015, "{track}");
                assert!((note.2 - expected.2).abs() < 0.0015, "{track}");
            }
        }
        assert_eq!(expected.len(), 0, "notes without a track");
        assert!(score.markers.iter().any(|(time, _)| *time <= 0.0));

        assert!((score.length - LENGTH as f64).abs() < 0.0015);
    }
}

/// The entries of a MIDI file as the program `midicsv` lists them.
fn entries(csv: &str) -> Vec<(usize, u64, Entry)> {
    let entry = |line: &str| {
        let fields: Vec<_> = line.splitn(4, ", ").collect();
        let numbers = || fields[3].split(", ").map(|n| n.parse().expect("a number"));
        let byte = |index| numbers().nth(index).map(|n: u32| n as u8).expect("a field");
        let text = || fields[3].trim_matches('"').to_owned();
        let entry = match fields[2] {
            "Header" | "Start_track" | "End_of_file" => return None,
            "Title_t" => Entry::Name(text()),
            "Tempo" => Entry::Tempo(numbers().next().expect("a tempo")),
            "Marker_t" => Entry::Marker(text()),
            "Note_on_c" => Entry::NoteOn {
                channel: byte(0),
                key: byte(1),
                velocity: byte(2),
            },
            "Note_off_c" => Entry::NoteOff {
                channel: byte(0),
                key: byte(1),
            },
            "End_track" => Entry::End,
            other => panic!("unexpected {other}"),
        };
        let track = fields[0].parse().expect("a track");
        Some((track, fields[1].parse().expect("a tick"), entry))
    };
    csv.lines().filter_map(entry).collect()
}

/// Checks what the program `ffprobe` says about an audio file.
fn assert_probe(path: &str, rate: u32, frames: usize) {
    let show = "stream=codec_name,sample_rate,channels,duration_ts";
    let probe = ["-v", "error", "-of", "csv=p=0", "-show_entries", show, path];
    if let Some(found) = tools::run("ffprobe", &probe) {
        let found = String::from_utf8(found).expect("a text");
        assert_eq!(found.trim(), format!("pcm_s24le,{rate},2,{frames}"));
    }
}

#[test]
fn other_rates_change_only_how_many_samples_there_are() {
    // Of each quarter of a second, so that it follows the fades. The drone has no noise.
    let levels = |files: &Memory, hertz: u32| -> Vec<f32> {
        let drone = samples(files, "drone.wav");
        let quarters = drone.chunks_exact(hertz as usize / 2);
        let level = |quarter: &[f32]| quarter.iter().map(|s| s * s).sum::<f32>() / hertz as f32;
        quarters.map(|quarter| level(quarter).sqrt()).collect()
    };
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    for hertz in [8_000, 44_100, 96_000] {
        let rate = Rate::new(hertz).expect("a rate in the range");
        for manner in [Manner::AsHeard, Manner::FinishedPiece] {
            let files = export_with(at_start(rate), Vec::new(), manner, EVERYTHING);
            let usual = export(manner).file("notes.mid");
            assert!(files.file("notes.mid") == usual, "the notes at {hertz}");
            assert_lined_up(&files);
            if manner == Manner::AsHeard {
                let usual = levels(export(manner), SAMPLE_RATE);
                // The scene has noise, which is not the same at another rate. Through the glue, it moves
                // the gain of the drone a little.
                assert_close(&levels(&files, hertz), &usual, peak(&usual) * 0.05);
                let path = folder.join(format!("{hertz}.wav"));
                fs::write(&path, files.file("mix.wav")).expect("a written file");
                let frames = LENGTH as usize * hertz as usize;
                assert_eq!(samples(&files, "mix.wav").len(), 2 * frames);
                assert_probe(path.to_str().expect("a plain path"), hertz, frames);
            }
        }
    }
}

#[test]
fn independent_readers_find_the_same_in_the_files() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    for (manner, prefix) in [
        (Manner::AsHeard, "heard"),
        (Manner::FinishedPiece, "finished"),
    ] {
        let files = export(manner);
        for name in ["mix.wav", "reverb.wav"] {
            let path = folder.join(format!("{prefix}-{name}"));
            fs::write(&path, files.file(name)).expect("a written file");
            let path = path.to_str().expect("a plain path");
            let expected = samples(files, name);
            assert_probe(path, 48_000, expected.len() / 2);
            let decode = ["-v", "error", "-i", path, "-f", "f32le", "-"];
            if let Some(decoded) = tools::run("ffmpeg", &decode) {
                let decoded = decoded.as_chunks::<4>().0.iter();
                let decoded: Vec<_> = decoded.map(|bytes| f32::from_le_bytes(*bytes)).collect();
                assert_close(&decoded, &expected, 0.0);
            }
        }

        let path = folder.join(format!("{prefix}-notes.mid"));
        fs::write(&path, files.file("notes.mid")).expect("a written file");
        let path = path.to_str().expect("a plain path");
        if let Some(csv) = tools::run("midicsv", &[path]) {
            let csv = String::from_utf8(csv).expect("a text");
            assert!(csv.starts_with("0, 0, Header, 1, 7, 960\n"), "{csv}");
            let found = Score::from_entries(960, entries(&csv));
            assert_eq!(found, Score::read(&files.file("notes.mid")));
        }
    }
}
