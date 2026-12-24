//! Runs the command as a user would.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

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
fn writes_the_mix_to_a_folder_named_after_the_music_by_default() {
    let folder = folder("default");
    let output = soundscape(&folder, "render --length 1");
    assert_eq!(output.stdout, b"everyday-1/mix.wav\n");
    let report = String::from_utf8(output.stderr).expect("a text");
    let expected = "times faster than real time, ";
    assert!(report.contains(expected), "{report}");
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
    for (arguments, expected) in [
        ("render --scene nowhere", "the scenes are everyday"),
        ("render --start later", "a time looks like"),
        ("render --length 0", "more than 0"),
        ("render --changes none.json", "cannot read none.json"),
        ("render --changes bad.json", "bad.json is not valid"),
        ("render --out bad.json", "cannot create bad.json"),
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
