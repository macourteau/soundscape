//! Runs the command as a user would.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::LazyLock,
};

use soundscape_engine::{scenes::Scene, time::SampleTime};
use soundscape_session::{Command as Request, Failure, Replay, Session};

/// An empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).expect("a removable folder");
    }
    fs::create_dir_all(&folder).expect("a new folder");
    folder
}

/// Runs the command in a folder.
fn soundscape(folder: &Path, arguments: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_soundscape"))
        .current_dir(folder)
        .args(arguments.split_whitespace())
        .output()
        .expect("the command runs")
}

/// Runs the command, which must succeed, and returns the files it names with their contents.
fn files(folder: &Path, arguments: &str) -> Vec<(String, Vec<u8>)> {
    let output = soundscape(folder, arguments);
    assert!(output.status.success(), "{output:?}");
    let paths = String::from_utf8(output.stdout).expect("a text");
    let read = |path: &str| fs::read(folder.join(path)).expect("a file");
    paths
        .lines()
        .map(|path| (path.to_owned(), read(path)))
        .collect()
}

/// Runs the command, which must fail without writing anything, and returns what it says.
fn complaint(folder: &Path, arguments: &str) -> String {
    let before = fs::read_dir(folder).expect("a folder").count();
    let output = soundscape(folder, arguments);
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(fs::read_dir(folder).expect("a folder").count(), before);
    String::from_utf8(output.stderr).expect("a text")
}

fn seconds(wav: &[u8]) -> f64 {
    // Stereo, 3 bytes per sample, after a header of 68 bytes.
    (wav.len() - 68) as f64 / (48_000.0 * 6.0)
}

#[test]
fn same_command_gives_the_same_files() {
    let folder = folder("twice");
    fs::write(
        folder.join("changes.json"),
        r#"[{ "at": "0:03", "set": { "tempo": 90000 } }]"#,
    )
    .expect("a written file");
    let render = "render --seed 9 --start 0:02 --length 4.5 --mix --stems --midi";
    for manner in ["heard", "finished-piece"] {
        let arguments = format!("{render} --as {manner} --changes changes.json --out out");
        let first = files(&folder, &arguments);
        assert_eq!(first.len(), 14);
        assert!(first == files(&folder, &arguments), "{manner}");

        let length = seconds(&first[0].1);
        if manner == "heard" {
            assert!((length - 4.5).abs() < 0.003, "{length}");
        } else {
            assert!(length > 7.0, "{length}");
        }
    }
}

#[test]
fn changes_are_applied_before_and_during_the_stretch() {
    let folder = folder("changes");
    let mut notes = Vec::new();
    for at in ["0:01", "0:03", "0:09"] {
        let change = format!(r#"[{{ "at": "{at}", "set": {{ "tempo": 90000 }} }}]"#);
        fs::write(folder.join("changes.json"), change).expect("a written file");
        let render = "render --start 0:02 --length 2 --midi --changes changes.json";
        let [(path, bytes)] = &files(&folder, render)[..] else {
            panic!("more than the notes");
        };
        assert_eq!(path, "everyday-1/notes.mid");
        notes.push(bytes.clone());
    }
    assert!(notes[0] != notes[1] && notes[1] != notes[2] && notes[0] != notes[2]);
}

#[test]
fn late_start_continues_the_same_music() {
    let folder = folder("late");
    let whole = files(&folder, "render --length 12 --out whole");
    let late = files(&folder, "render --start 4 --length 8 --out late");
    // From 6 to 10 seconds of the timeline, no fade applies to either.
    let part = |wav: &[u8], from: usize| wav[68 + from * 288_000..][..4 * 288_000].to_vec();
    assert!(part(&whole[0].1, 6) == part(&late[0].1, 2));
}

#[test]
fn a_seek_leads_back_to_the_same_notes() {
    let folder = folder("seek");
    // From 24 seconds back, the sound is not computed from the beginning again.
    let stretch = "render --start 0:24 --length 20 --midi";
    let straight = files(&folder, &format!("{stretch} --out straight"));
    let sought = files(&folder, &format!("{stretch} --seek-from 0:30 --out sought"));
    assert!(straight[0].1.len() > 100);
    assert!(straight[0].1 == sought[0].1, "the notes");
    for (options, reason) in [
        ("--start 0:13 --seek-from 0:12", "a seek goes back"),
        (
            "--start 0:13 --seek-from 0:20 --rate 44100",
            "a seek works at 48000 Hz only",
        ),
    ] {
        let said = complaint(&folder, &format!("render {options}"));
        assert!(said.contains(reason), "{said}");
    }
}

#[test]
fn graph_plays_the_same_music_in_files_of_the_same_length() {
    let folder = folder("graph");
    let changes = r#"[
        { "at": "0", "set": { "tempo": 60000 } },
        { "at": "0:03", "set": { "tempo": 90000 } }
    ]"#;
    fs::write(folder.join("changes.json"), changes).expect("a written file");
    let render = "render --start 0:02 --length 3 --changes changes.json --mix --stems --midi";
    let engine = files(&folder, &format!("{render} --out engine"));
    let graph = files(&folder, &format!("{render} --through graph --out graph"));
    let sizes = |files: &[(String, Vec<u8>)]| files.iter().map(|f| f.1.len()).collect::<Vec<_>>();
    assert_eq!(sizes(&graph), sizes(&engine));
    assert_eq!(graph.len(), 14);
    let same = |name: &str| {
        let named = |(path, _): &&(String, Vec<u8>)| path.ends_with(name);
        graph.iter().find(named).expect("a file").1 == engine.iter().find(named).expect("a file").1
    };
    assert!(same("notes.mid"));
    assert!(!same("mix.wav"), "both played by the engine");
}

#[test]
fn writes_the_mix_to_a_folder_named_after_the_music_by_default() {
    let folder = folder("default");
    let output = soundscape(&folder, "render --length 1");
    assert_eq!(output.stdout, b"everyday-1/mix.wav\n");
    let report = String::from_utf8(output.stderr).expect("a text");
    let expected = "times faster than real time, ";
    assert!(report.contains(expected), "{report}");
}

#[test]
fn rate_changes_only_how_many_samples_the_audio_has() {
    let folder = folder("rates");
    save(&PLAYED, folder.join("evening.json"));
    let what = "--replay evening.json --length 8 --mix --midi";
    let render = |rate: &str| files(&folder, &format!("render {what} {rate}"));
    let usual = render("");
    assert!(usual == render("--rate 48000"), "the default");
    for (rate, samples) in [("44.1k", 44_100), ("11111", 11_111), ("96000", 96_000)] {
        let other = render(&format!("--rate {rate}"));
        assert_eq!(other[0].1.len(), 68 + 8 * samples * 6);
        assert!(other[1] == usual[1], "the notes at {rate}");
    }
}

/// The recipe of eight seconds that a listener played with.
static PLAYED: LazyLock<Replay> = LazyLock::new(|| {
    let scene = Scene::Everyday;
    let mut session = Session::new(9, scene.controls(), Some(scene.name().to_owned()), false);
    for (second, request) in [
        (1, r#"{ "setControl": { "tempo": 90000 } }"#),
        (2, r#"{ "changeScene": { "name": "Everyday" } }"#),
        (3, r#""cancelSceneChange""#),
        (4, r#""moveOn""#),
        (
            5,
            r#"{ "setControl": { "level": { "element": "bells", "range": { "low": 1000, "high": 1000 } } } }"#,
        ),
        (8, r#"{ "setPaused": true }"#),
    ] {
        while session.time() < SampleTime(second * 48_000) {
            session.render();
        }
        let request: Request = serde_json::from_str(request).expect("a request");
        session
            .execute(request)
            .expect("a request that makes sense");
    }
    session.replay()
});

fn save(replay: &Replay, path: PathBuf) {
    let text = serde_json::to_string(replay).expect("a text");
    fs::write(path, text).expect("a written file");
}

#[test]
fn replay_file_and_the_same_changes_give_the_same_files() {
    let folder = folder("replay");
    save(&PLAYED, folder.join("evening.json"));
    let changes = r#"[
        { "at": "0:01", "set": { "tempo": 90000 } },
        { "at": "0:02", "scene": "everyday" },
        { "at": "0:03", "press": "cancelSceneChange" },
        { "at": "0:04", "press": "moveOn" },
        { "at": "0:05", "set": { "level": { "element": "bells", "range": { "low": 1000, "high": 1000 } } } }
    ]"#;
    fs::write(folder.join("changes.json"), changes).expect("a written file");
    let kinds = "--mix --stems --midi";
    let render = |arguments: &str| files(&folder, &format!("render {kinds} {arguments}"));
    let contents = |files: Vec<(String, Vec<u8>)>| {
        let contents = files.into_iter().map(|(_, contents)| contents);
        contents.collect::<Vec<_>>()
    };

    // Without a stretch, it is the whole timeline.
    let whole = render("--replay evening.json");
    assert_eq!(whole[0].0, "evening/mix.wav");
    assert!((seconds(&whole[0].1) - 8.0).abs() < 0.003);
    let again = render("--seed 9 --length 8 --changes changes.json --out again");
    assert!(contents(whole) == contents(again), "everything");

    let late = render("--replay evening.json --start 4.5 --as finished-piece --out late");
    let again = "--seed 9 --start 4.5 --length 3.5 --as finished-piece --out again";
    let again = render(&format!("{again} --changes changes.json"));
    assert!(contents(late) == contents(again), "a stretch");
}

#[test]
fn replay_file_of_another_engine_is_rendered_with_a_warning() {
    let folder = folder("older");
    let mut replay = PLAYED.clone();
    save(&replay, folder.join("same.json"));
    replay.engine = "older".to_owned();
    save(&replay, folder.join("older.json"));
    let render = |file: &str| {
        let output = soundscape(&folder, &format!("render --length 20 --replay {file}"));
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stderr).expect("a text")
    };
    let [same, older] = ["same.json", "older.json"].map(render);
    let warning = "another version of the engine";
    assert!(older.contains(warning) && !same.contains(warning));
    assert!(same.contains("The stretch ends at 0:08, where the replay file does"));
    let mix = |name: &str| fs::read(folder.join(name).join("mix.wav")).expect("the mix");
    assert!((seconds(&mix("same")) - 8.0).abs() < 0.003);
    assert!(mix("same") == mix("older"), "the same music");
}

#[test]
fn replay_file_of_a_failure_goes_on_past_it() {
    let folder = folder("failure");
    let mut replay = PLAYED.clone();
    replay.failure = Some(Failure {
        time: SampleTime(9 * 48_000),
        reason: "too loud".to_owned(),
    });
    save(&replay, folder.join("failure.json"));
    let output = soundscape(&folder, "render --midi --mix --replay failure.json");
    assert!(output.status.success(), "{output:?}");
    let report = String::from_utf8(output.stderr).expect("a text");
    assert!(
        report.contains("Playback failed after 0:09: too loud"),
        "{report}"
    );
    let mix = fs::read(folder.join("failure/mix.wav")).expect("the mix");
    assert!((seconds(&mix) - 29.0).abs() < 0.003);
}

#[test]
fn lists_the_scenes() {
    let output = soundscape(&folder("scenes"), "scenes");
    let scenes = String::from_utf8(output.stdout).expect("a text");
    assert!(scenes.lines().any(|scene| scene == "everyday"), "{scenes}");
}

#[test]
fn mistakes_are_explained_before_anything_is_written() {
    let folder = folder("mistakes");
    fs::write(folder.join("bad.json"), "[{").expect("a written file");
    save(&PLAYED, folder.join("played.json"));
    for (arguments, expected) in [
        ("render --scene nowhere", "the scenes are everyday"),
        ("render --start later", "a time looks like"),
        ("render --length 0", "more than 0"),
        ("render --rate 7999", "a whole number from 8000 to 192000"),
        ("render --rate 11.1111k", "a whole number from 8000"),
        ("render --changes none.json", "cannot read none.json"),
        ("render --changes bad.json", "bad.json is not valid"),
        ("render --out bad.json", "cannot create bad.json"),
        ("render --replay none.json", "cannot read none.json"),
        (
            "render --replay bad.json",
            "bad.json is not a valid replay file",
        ),
        (
            "render --replay played.json --start 9",
            "the replay file ends at 0:08",
        ),
        (
            "render --replay played.json --seed 1",
            "cannot be used with '--seed",
        ),
        (
            "render --replay played.json --scene everyday",
            "cannot be used with '--scene",
        ),
        (
            "render --replay played.json --changes bad.json",
            "cannot be used with '--changes",
        ),
    ] {
        let complaint = complaint(&folder, arguments);
        assert!(complaint.contains(expected), "{complaint}");
    }
}

#[test]
fn change_after_the_stretch_is_reported() {
    let folder = folder("outside");
    let change = r#"[{ "at": "2", "set": { "tempo": 90000 } }]"#;
    fs::write(folder.join("changes.json"), change).expect("a written file");
    let output = soundscape(
        &folder,
        "render --start 0.5 --length 1.5 --midi --changes changes.json",
    );
    let report = String::from_utf8(output.stderr).expect("a text");
    assert!(report.contains("The change at 0:02 has no effect: the stretch ends at 0:02"));
}
