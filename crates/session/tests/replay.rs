//! The recipe of a timeline: it gives the same music again, from the beginning.

mod common;

use common::{Host, SECOND, SEED, brightness, level, play_block, sparse, tempo};
use soundscape_engine::{Engine, element::Element, event::TimedEvent, scenes::Scene};
use soundscape_session::{Command, LoggedChange, Reach, Replay, SceneMark, SeekChoice, Update};

fn change_scene(name: &str) -> Command {
    Command::ChangeScene {
        name: name.to_owned(),
        controls: Some(vec![level(Element::Bells, 0), brightness(900)]),
    }
}

/// Everything that happened on the timeline as shown, put together from what the page was told.
fn events(host: &Host) -> Vec<TimedEvent> {
    let mut events: Vec<TimedEvent> = Vec::new();
    for update in &host.updates {
        match update {
            Update::Timeline(timeline) => events.clone_from(&timeline.events),
            Update::Cut(time) => events.retain(|timed| timed.time < *time),
            Update::Event(event) => events.push(*event),
            _ => {}
        }
    }
    events
}

/// Writes the recipe to a file and reads it again.
fn written_and_read(replay: &Replay) -> Replay {
    let text = serde_json::to_string(replay).expect("a text");
    serde_json::from_str(&text).expect("the same recipe")
}

#[test]
fn replay_gives_the_same_music_after_everything_a_listener_can_do() {
    let mut host = Host::new(sparse());
    host.play(10);
    for step in 1..50 {
        host.set(brightness(10 * step));
        host.play_blocks(3);
    }
    host.tell(change_scene("Left again"));
    host.play(6);
    host.set(tempo(90));
    host.tell(Command::CancelSceneChange);
    host.play(5);
    host.tell(Command::StayLikeThis);
    host.play(8);
    host.tell(Command::MoveOn);
    host.play(10);
    host.seek(14);
    host.choose(SeekChoice::ReplayChanges);
    host.play(12);
    host.set(level(Element::Drone, 300));
    host.play(40);

    let mut opened = Host::of(host.storage.open());
    opened.storage = host.storage.clone();
    opened.play(4);
    opened.tell(change_scene("Mine"));
    opened.play(8);
    // Without storage, nothing before the last five minutes can be reached.
    opened.session.stop_saving();
    let last = opened.play(5 * 60 + 10);

    let replay = written_and_read(&opened.session.replay());
    let reach = opened.last(|update| match update {
        Update::Reach(Reach { earliest, .. }) => Some(*earliest),
        _ => None,
    });
    assert!(replay.changes.len() > 50);
    assert!(replay.changes.iter().all(|logged| logged.time < reach));
    let scenes: Vec<_> = replay.scenes.iter().map(|mark| mark.name.clone()).collect();
    let expected = ["Sparse", "Left again", "Sparse", "Mine"];
    assert_eq!(scenes, expected.map(|name| Some(name.to_owned())));

    let mut controls = Scene::Everyday.controls();
    for &setting in &replay.settings {
        controls.apply(setting).expect("a valid setting");
    }
    assert_eq!((replay.seed, controls), (SEED, sparse()));
    let changes: Vec<_> = replay.changes.iter().map(|l| (l.time, l.change)).collect();
    let mut engine = Engine::new(replay.seed, controls);
    let mut again = Vec::new();
    let mut sound = Vec::new();
    while engine.time() < replay.length {
        let (block, events) = play_block(&mut engine, &changes);
        again.extend(events);
        sound.push(block);
    }
    assert_eq!(again, events(&opened));
    assert!(sound.ends_with(&last[last.len() - 60 * SECOND..]));
}

#[test]
fn replay_leaves_out_what_was_not_played() {
    let mut host = Host::new(sparse());
    host.play(10);
    host.set(tempo(90));
    host.tell(change_scene("Mine"));
    let replay = host.session.replay();
    assert_eq!(
        (replay.length, replay.changes.len()),
        (common::seconds(10), 0)
    );
    let first = SceneMark {
        time: common::seconds(0),
        name: Some("Sparse".to_owned()),
    };
    assert_eq!(replay.scenes, [first]);

    // They lead on to what comes next.
    let ahead = host.session.replay_ahead();
    assert_eq!((ahead.length, ahead.scenes.len()), (replay.length, 2));
    let waiting = |logged: &LoggedChange| logged.time == replay.length;
    assert!(ahead.changes.len() > 1 && ahead.changes.iter().all(waiting));

    // Changes that wait to be replayed after a seek are still to come.
    host.play(5);
    assert!(host.session.replay().changes.len() > 1);
    host.seek(5);
    host.choose(SeekChoice::ReplayChanges);
    host.play(1);
    host.set(level(Element::Drone, 0));
    host.play(1);
    let replay = host.session.replay();
    assert_eq!(
        (replay.length, replay.changes.len()),
        (common::seconds(7), 1)
    );
}
