//! Exports a stretch in both manners and compares the files with what a performer plays.

mod common;

use std::{collections::BTreeMap, fs, path::Path, sync::LazyLock};

use common::{
    memory::Memory,
    score::{Entry, Score},
    tools,
};
use soundscape_engine::{
    Composition,
    audio::{BLOCK, Rate, SAMPLE_RATE, StereoBlock},
    element::Element,
    event::Event,
    mixer::BusId,
    scenes::{ControlChange, Scene},
    time::{SampleTime, Tempo},
};
use soundscape_export::{Contents, Export, Manner, direct};
use soundscape_session::LoggedChange;
use soundscape_sound::{Performer, Quality};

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
    render_with(manner, rate, Vec::new(), EVERYTHING, END)
}

/// Exports from the start of the stretch to `end` while these changes happen.
fn render_with(
    manner: Manner,
    rate: Rate,
    changes: Vec<LoggedChange>,
    contents: Contents,
    end: SampleTime,
) -> Memory {
    let (performer, music) = begin(manner, rate, &changes);
    let storage = Memory::default();
    let export = Export::new(performer, music, changes, end, manner, contents, storage);
    finish(export.expect("new files"))
}

fn finish(mut export: Export<Memory>) -> Memory {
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

/// What a performer plays in the stretch at one place, left and right alternating, with its latency
/// taken off.
fn played(manner: Manner, output: impl Fn(&Performer) -> &StereoBlock) -> Vec<f32> {
    let (mut performer, _) = begin(manner, Rate::CLOCK, &[]);
    let latency = performer.latency();
    assert!(latency > 0, "nothing to take off");
    let mut samples = Vec::new();
    for _ in 0..blocks(LENGTH) + latency.div_ceil(BLOCK) {
        performer.render();
        let block = output(&performer);
        let frames = block.left.iter().zip(&block.right);
        samples.extend(frames.flat_map(|(left, right)| [*left, *right]));
    }
    samples.drain(..2 * latency);
    samples.truncate(both_channels(LENGTH));
    samples
}

/// The buses in the order of `STEMS`.
fn buses() -> impl Iterator<Item = BusId> {
    let elements = Element::ALL.map(BusId::Element).into_iter();
    elements.chain([
        BusId::Reverb,
        BusId::Echo,
        BusId::PingPongEcho,
        BusId::LongEcho,
    ])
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
fn stems_are_what_goes_into_the_main_mix() {
    for (manner, whole) in [
        (Manner::AsHeard, 2..LENGTH - 2),
        (Manner::FinishedPiece, 0..LENGTH),
    ] {
        let range = both_channels(whole.start)..both_channels(whole.end);
        for (name, id) in STEMS.into_iter().zip(buses()) {
            let stem = &samples(export(manner), name)[range.clone()];
            let played = played(manner, |performer| performer.stem(id));
            assert_close(stem, &played[range.clone()], 1e-6);
        }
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
fn stretch_as_heard_fades_at_each_end() {
    let heard = samples(export(Manner::AsHeard), "mix.wav");
    let played = played(Manner::AsHeard, Performer::output);
    assert_eq!(heard.len(), played.len());
    let quarter = both_channels(1) / 2;
    for range in [0..quarter, heard.len() - quarter..heard.len()] {
        assert!(peak(&heard[range.clone()]) < peak(&played[range]) * 0.2);
    }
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
fn control_changes_belong_to_the_stretch_only() {
    let contents = Contents {
        mix: false,
        stems: false,
        midi: true,
    };
    let notes = |at: Option<u64>| {
        let changes = at.map(|at| tempo(at, Tempo::MAX)).into_iter().collect();
        let files = render_with(Manner::FinishedPiece, Rate::CLOCK, changes, contents, END);
        files.file("notes.mid")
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
fn assert_directed(mut player: Performer, changes: &[LoggedChange], piece: &[f32]) {
    let mut expected: Vec<f32> = Vec::new();
    let late = 2 * player.latency();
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
    // At the lowest rate, the performer writes eleven blocks ahead.
    for hertz in [8_000, SAMPLE_RATE] {
        let rate = Rate::new(hertz).expect("a rate in the range");
        let (manner, changes) = (Manner::FinishedPiece, two_changes());
        let piece = render_with(manner, rate, changes.clone(), EVERYTHING, END);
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
        let performer = Performer::resume(music.clone(), rate, Quality::File, direct);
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

#[test]
fn end_is_rounded_up_to_a_whole_block() {
    let contents = Contents {
        mix: true,
        stems: false,
        midi: false,
    };
    let end = SampleTime(START * SECOND + 1);
    let storage = render_with(Manner::AsHeard, Rate::CLOCK, Vec::new(), contents, end);
    assert_eq!(storage.names(), ["mix.wav"]);
    assert_eq!(samples(&storage, "mix.wav").len(), 2 * BLOCK);
}

/// A note as (track, key, start, end), in seconds from the start of the stretch.
type PlainNote = (String, u8, f64, f64);

/// The notes of the music in the stretch, cut off at both ends, and how many of them were
/// already sounding or go on after it.
fn played_notes(manner: Manner) -> (Vec<PlainNote>, usize, usize) {
    let (_, mut music) = begin(manner, Rate::CLOCK, &[]);
    let start = music.time();
    let opening = music.playing().events(start).into_iter();
    let mut events: Vec<_> = opening.map(|timed| (0, timed.event)).collect();
    let is_short = |e| matches!(e, Element::Bells | Element::Leads | Element::Percussion);
    if manner == Manner::FinishedPiece {
        events.retain(|(_, e)| !matches!(e, Event::NoteOn(note) if is_short(note.element)));
    }
    let earlier = events.len();
    for _ in 0..blocks(LENGTH) {
        let timed = music.write().events.iter();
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
            let files = render(manner, rate);
            let usual = export(manner).file("notes.mid");
            assert!(files.file("notes.mid") == usual, "the notes at {hertz}");
            assert_eq!(files.names(), export(manner).names());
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
