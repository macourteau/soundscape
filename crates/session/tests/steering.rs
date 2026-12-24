//! Scenes, "Stay like this" and "Move on": what is heard after a seek, and what the page is told.

mod common;

use common::{
    FADED, Host, SECOND, SEED, UNCHANGED, brightness, engine_at, level, seconds, sparse, tempo,
};
use soundscape_engine::{
    element::Element,
    event::{Event, TimedEvent},
    scenes::{Change, ControlChange, Course, LevelRange, Moment, Temperature},
    time::SampleTime,
};
use soundscape_session::{
    Command, CommandError, SceneMark, SceneState, SeekChoice, Session, Timeline, Update,
};

type Changes = Vec<(SampleTime, Change)>;

const SPARSE: &str = "Sparse";

/// What the scene "Mine" has that [`sparse`] does not.
fn mine() -> [ControlChange; 2] {
    [level(Element::Bells, 0), brightness(900)]
}

fn change_scene() -> Command {
    let levels = Element::ALL.map(|element| ControlChange::Level {
        element,
        range: sparse().levels[element],
    });
    let controls = levels.into_iter().chain(mine()).collect();
    Command::ChangeScene {
        name: "Mine".to_owned(),
        controls: Some(controls),
    }
}

/// The changes back from that scene.
fn back() -> [ControlChange; 2] {
    let range: LevelRange = sparse().levels[Element::Bells];
    let element = Element::Bells;
    [
        ControlChange::Level { element, range },
        ControlChange::Brightness(sparse().brightness),
    ]
}

fn glide(second: u64, changes: [ControlChange; 2]) -> Changes {
    changes
        .map(|c| (seconds(second), Change::Glide(c)))
        .to_vec()
}

fn at_once(second: u64, changes: [ControlChange; 2]) -> Changes {
    changes.map(|c| (seconds(second), Change::Set(c))).to_vec()
}

fn course(second: u64, course: Course) -> Changes {
    vec![(seconds(second), Change::Course(course))]
}

fn moment(changes: &Changes, second: u64) -> Moment {
    let engine = engine_at(sparse(), changes, seconds(second));
    engine.moment().expect("the music has begun")
}

fn scene(host: &Host) -> (String, bool) {
    let SceneState { name, changing } = host.last(|update| match update {
        Update::Scene(state) => Some(state.clone()),
        _ => None,
    });
    (name.expect("a scene"), changing)
}

fn temperature(host: &Host) -> Temperature {
    host.last(|update| match update {
        Update::Temperature(temperature) => Some(*temperature),
        _ => None,
    })
}

/// The scenes on the page's timeline, put together from what it was told.
fn marks(host: &Host) -> Vec<(u64, String)> {
    let mut marks: Vec<SceneMark> = Vec::new();
    for update in &host.updates {
        match update {
            Update::Timeline(Timeline { scenes, .. }) => marks.clone_from(scenes),
            Update::SceneMark(mark) => marks.push(mark.clone()),
            Update::Cut(time) => marks.retain(|mark| mark.time < *time),
            _ => {}
        }
    }
    let second = |time: SampleTime| time.0 / seconds(1).0;
    marks
        .into_iter()
        .map(|mark| (second(mark.time), mark.name.expect("a scene")))
        .collect()
}

fn sought(mut host: Host, second: u64, choice: SeekChoice) -> Host {
    host.seek(second);
    host.choose(choice);
    host.play(FADED);
    host
}

/// The scene changes at 10 seconds, and playback has come to 20.
fn during_a_scene_change() -> Host {
    let mut host = Host::new(sparse());
    host.play(10);
    host.tell(change_scene());
    host.play(10);
    assert_eq!(scene(&host), ("Mine".to_owned(), true));
    host
}

#[test]
fn scene_change_glides_and_can_be_cancelled_on_the_way() {
    let mut host = during_a_scene_change();
    host.tell(Command::CancelSceneChange);
    assert_eq!(scene(&host), (SPARSE.to_owned(), false));
    let changes = [glide(10, mine()), glide(20, back())].concat();
    host.assert_sounds_like(sparse(), &changes, 10);
    assert_eq!(
        host.session.execute(Command::CancelSceneChange),
        Err(CommandError::NoSceneChange)
    );
    let expected = [
        (0, SPARSE.to_owned()),
        (10, "Mine".to_owned()),
        (20, SPARSE.to_owned()),
    ];
    assert_eq!(marks(&host), expected);

    let mut completed = during_a_scene_change();
    completed.play(16);
    assert_eq!(scene(&completed), ("Mine".to_owned(), false));
    assert!(
        completed
            .session
            .execute(Command::CancelSceneChange)
            .is_err()
    );
}

#[test]
fn cancelled_scene_change_stays_cancelled_when_a_control_moves() {
    for is_paused in [false, true] {
        let mut host = during_a_scene_change();
        if is_paused {
            host.tell(Command::SetPaused(true));
        }
        host.tell(Command::CancelSceneChange);
        host.set(tempo(90));
        assert_eq!(scene(&host), (SPARSE.to_owned(), false));
        assert_eq!(
            host.session.execute(Command::CancelSceneChange),
            Err(CommandError::NoSceneChange)
        );
    }
}

#[test]
fn seek_to_before_a_scene_change_offers_all_three_choices() {
    let replayed = sought(during_a_scene_change(), 5, SeekChoice::ReplayChanges);
    let kept = sought(during_a_scene_change(), 5, SeekChoice::KeepCurrent);
    let restored = sought(during_a_scene_change(), 5, SeekChoice::RestoreEarlier);
    let cases = vec![
        (replayed, glide(10, mine()), "Mine", true),
        // The controls are where the scene change was going, at once.
        (kept, at_once(5, mine()), "Mine", false),
        (restored, vec![], SPARSE, false),
    ];
    for (mut host, changes, name, changing) in cases {
        host.assert_sounds_like(sparse(), &changes, 10);
        assert_eq!(scene(&host), (name.to_owned(), changing));
    }
}

#[test]
fn seek_into_a_scene_change_goes_on_with_it() {
    let seek = |choice| {
        let mut host = during_a_scene_change();
        host.set(tempo(90));
        host.play(5);
        sought(host, 14, choice)
    };
    let with_tempo =
        |second| [glide(10, mine()), vec![(seconds(second), tempo(90).into())]].concat();
    let cases = vec![
        (seek(SeekChoice::ReplayChanges), with_tempo(20)),
        (seek(SeekChoice::KeepCurrent), with_tempo(14)),
        (seek(SeekChoice::RestoreEarlier), glide(10, mine())),
    ];
    for (mut host, changes) in cases {
        assert_eq!(scene(&host), ("Mine".to_owned(), true));
        host.assert_sounds_like(sparse(), &changes, 8);
        // It can still be cancelled. The tempo was the listener's own choice.
        host.tell(Command::CancelSceneChange);
        let changes = [changes, glide(26, back())].concat();
        host.assert_sounds_like(sparse(), &changes, 5);
        assert_eq!(scene(&host).0, SPARSE.to_owned());
    }
}

#[test]
fn scene_chosen_during_a_replay_ends_it() {
    let mut host = Host::new(sparse());
    host.play(12);
    host.set(tempo(90));
    host.play(8);
    let mut host = sought(host, 3, SeekChoice::ReplayChanges);
    host.play(1);
    host.tell(change_scene());
    host.assert_sounds_like(sparse(), &glide(8, mine()), 10);
}

#[test]
fn scene_chosen_while_a_seek_is_prepared_holds_at_the_target() {
    let start = || {
        let mut host = Host::new(sparse());
        host.play(12);
        host.set(tempo(90));
        host.play(8);
        host.seek(5);
        host
    };
    for (choice, changes) in [
        (SeekChoice::ReplayChanges, glide(5, mine())),
        (SeekChoice::RestoreEarlier, at_once(5, mine())),
    ] {
        let mut host = start();
        host.choose(choice);
        host.tell(change_scene());
        host.play(FADED);
        host.assert_sounds_like(sparse(), &changes, 5);
        assert_eq!(scene(&host).0, "Mine".to_owned());
    }
}

#[test]
fn scene_changed_and_cancelled_while_paused_leaves_nothing_behind() {
    let mut host = Host::new(sparse());
    host.play(10);
    host.tell(Command::SetPaused(true));
    host.set(tempo(90));
    host.tell(change_scene());
    assert_eq!(scene(&host), ("Mine".to_owned(), true));
    host.tell(Command::CancelSceneChange);
    assert_eq!(scene(&host), (SPARSE.to_owned(), false));
    host.assert_sounds_like(sparse(), &[(seconds(10), tempo(90))], 5);
    assert_eq!(marks(&host), [(0, SPARSE.to_owned())]);
}

#[test]
fn scene_chosen_again_takes_back_what_was_changed_since() {
    let mut host = Host::new(sparse());
    host.play(2);
    host.tell(change_scene());
    host.play(1);
    host.set(tempo(90));
    host.play(1);
    host.tell(change_scene());
    host.play(1);
    let mine = "Mine".to_owned();
    let begun = [(0, SPARSE.to_owned()), (2, mine.clone()), (4, mine)];
    assert_eq!(marks(&host), begun);
    host.tell(change_scene());
    host.play(1);
    assert_eq!(marks(&host), begun, "nothing was left to change");
}

fn is_asking(host: &Host) -> bool {
    host.last(|update| match update {
        Update::Seek(seek) => Some(seek.is_some_and(|seek| seek.asking)),
        _ => None,
    })
}

#[test]
fn what_was_set_at_the_target_itself_is_in_force_there() {
    for target in [0, 3] {
        // Keeping the settings of another scene logs them at the target.
        let mut host = Host::new(sparse());
        host.play(5);
        host.tell(change_scene());
        host.play(2);
        let mut host = sought(host, target, SeekChoice::KeepCurrent);
        host.play(1);
        let kept = at_once(target, mine());

        host.seek(target);
        assert!(!is_asking(&host), "nothing changed since");
        host.play(FADED);
        host.assert_sounds_like(sparse(), &kept, 2);
        assert_eq!(scene(&host), ("Mine".to_owned(), false));

        host.set(tempo(90));
        host.play(1);
        host.seek(target);
        assert!(is_asking(&host));
        host.choose(SeekChoice::RestoreEarlier);
        host.play(FADED);
        host.assert_sounds_like(sparse(), &kept, 4);
        assert_eq!(scene(&host), ("Mine".to_owned(), false));

        // A hidden tab cannot be asked, and offers the same settings later.
        host.set(tempo(90));
        host.play(1);
        host.seek_hidden(target);
        host.play(1);
        host.choose(SeekChoice::RestoreEarlier);
        host.play(FADED);
        host.assert_sounds_like(sparse(), &kept, 6);
        assert_eq!(scene(&host), ("Mine".to_owned(), false));
    }
}

#[test]
fn timeline_remembers_the_scene_it_began_in() {
    let mut host = Host::new(sparse());
    host.tell(change_scene());
    host.tell(Command::CancelSceneChange);
    assert_eq!(scene(&host), (SPARSE.to_owned(), false));
    host.play(5);
    host.tell(change_scene());
    host.play(1);
    let host = sought(host, 0, SeekChoice::KeepCurrent);
    let begun = [(0, SPARSE.to_owned()), (0, "Mine".to_owned())];
    assert_eq!(marks(&host), begun);
}

/// The listener stays with the moment at 10 seconds, and playback has come to 20.
fn while_staying() -> (Host, Moment) {
    let mut host = Host::new(sparse());
    host.play(10);
    host.tell(Command::StayLikeThis);
    host.play(10);
    (host, moment(&vec![], 10))
}

#[test]
fn staying_is_replayed_kept_or_undone_after_a_seek() {
    let (host, moment) = while_staying();
    assert_eq!(temperature(&host).now.thousandths(), 60);
    let quarter = 15 * 60;
    assert_eq!(temperature(&host).holds_until, Some(seconds(10 + quarter)));
    let stay = Course::Stay(moment);

    let mut replayed = sought(host, 5, SeekChoice::ReplayChanges);
    assert_eq!(temperature(&replayed).now, sparse().temperature);
    replayed.assert_sounds_like(sparse(), &course(10, stay), 10);
    assert_eq!(
        temperature(&replayed).holds_until,
        Some(seconds(10 + quarter))
    );

    // Doing it during the replay takes the place of doing it at 10 seconds.
    let mut earlier = sought(while_staying().0, 5, SeekChoice::ReplayChanges);
    earlier.tell(Command::StayLikeThis);
    earlier.play(3);
    assert_eq!(
        temperature(&earlier).holds_until,
        Some(seconds(9 + quarter))
    );

    // It stays near the same moment, for as long as if that was the present one.
    let mut kept = sought(while_staying().0, 5, SeekChoice::KeepCurrent);
    assert_eq!(temperature(&kept).holds_until, Some(seconds(5 + quarter)));
    kept.assert_sounds_like(sparse(), &course(5, stay), 10);

    let mut restored = sought(while_staying().0, 5, SeekChoice::RestoreEarlier);
    assert_eq!(temperature(&restored).holds_until, None);
    restored.assert_sounds_like(sparse(), UNCHANGED, 10);

    // At 14 seconds the listener wanted to stay.
    let mut within = while_staying().0;
    within.seek(14);
    within.play(FADED);
    assert_eq!(
        temperature(&within).holds_until,
        Some(seconds(10 + quarter))
    );
    within.assert_sounds_like(sparse(), &course(10, stay), 5);
}

#[test]
fn moving_on_is_replayed_but_not_taken_elsewhere() {
    let start = || {
        let mut host = Host::new(sparse());
        host.play(10);
        host.tell(Command::MoveOn);
        host.play(12);
        host
    };
    let move_on = Course::MoveOn(moment(&vec![], 10));
    assert!(temperature(&start()).now.thousandths() > 780);
    let mut replayed = sought(start(), 5, SeekChoice::ReplayChanges);
    replayed.assert_sounds_like(sparse(), &course(10, move_on), 10);
    let mut kept = sought(start(), 5, SeekChoice::KeepCurrent);
    kept.assert_sounds_like(sparse(), UNCHANGED, 10);

    // Nor when the settings are only chosen later.
    let mut late = start();
    late.seek_hidden(5);
    late.play(FADED);
    late.choose(SeekChoice::KeepCurrent);
    late.assert_sounds_like(sparse(), UNCHANGED, 10);
    for host in [&kept, &late] {
        assert_eq!(temperature(host).now, sparse().temperature);
    }
}

#[test]
fn another_scene_ends_staying_and_cancelling_it_goes_on_with_it() {
    let (mut host, moment) = while_staying();
    host.tell(change_scene());
    host.play(5);
    assert_eq!(temperature(&host).holds_until, None);
    host.tell(Command::CancelSceneChange);
    let stay = Course::Stay(moment);
    let changes = [
        course(10, stay),
        glide(20, mine()),
        course(20, Course::Free),
        glide(25, back()),
        course(25, stay),
    ];
    host.assert_sounds_like(sparse(), &changes.concat(), 10);
}

#[test]
fn temperature_is_told_a_few_times_per_second_while_it_moves() {
    let (host, _) = while_staying();
    let told = host.updates.iter().filter_map(|update| match update {
        Update::Temperature(temperature) => Some(temperature.now.thousandths()),
        _ => None,
    });
    let told: Vec<_> = told.collect();
    assert_eq!(
        (told[0], told[1]),
        (420, 420),
        "at the start, and when it begins to hold"
    );
    assert!(told.is_sorted_by(|a, b| a >= b));
    assert!((20..60).contains(&told.len()), "{} updates", told.len());
}

#[test]
fn opened_timeline_goes_on_with_its_scene_and_with_staying() {
    let mut host = Host::new(sparse());
    host.play(45);
    host.tell(Command::StayLikeThis);
    host.play(5);
    host.tell(change_scene());
    host.play(3);
    host.tell(Command::StayLikeThis);
    host.play(10);
    let save = host.storage.last.clone().expect("a save");
    assert_eq!(save.scene.as_deref(), Some("Mine"));
    let mut opened = Host::of(host.storage.open());
    opened.storage = host.storage.clone();
    assert_eq!(opened.session.time(), seconds(60));
    assert_eq!(scene(&opened), ("Mine".to_owned(), true));
    assert_eq!(
        temperature(&opened).holds_until,
        Some(seconds(53 + 15 * 60))
    );
    assert_eq!(
        marks(&opened),
        [(0, SPARSE.to_owned()), (50, "Mine".to_owned())]
    );

    let before: Changes = [
        course(45, Course::Stay(moment(&vec![], 45))),
        glide(50, mine()),
        course(50, Course::Free),
    ]
    .concat();
    let again = course(53, Course::Stay(moment(&before, 53)));
    opened.play(FADED);
    opened.assert_sounds_like(sparse(), &[before, again].concat(), 3);
}

/// Checks that what the page expects is what happens in the next 15 seconds.
fn assert_goes_as_planned(host: &mut Host) {
    host.work();
    let mut plan: Vec<TimedEvent> = Vec::new();
    for update in &host.updates {
        if let Update::Planned { from, events } = update {
            plan.retain(|timed| timed.time < *from);
            plan.extend(events);
        }
    }
    let now = host.session.time();
    plan.retain(|timed| timed.time >= now);
    let is_note = |timed: &TimedEvent| matches!(timed.event, Event::NoteOn(_));
    assert!(plan.iter().any(is_note));
    let known = host.updates.len();
    host.play(15);
    let played = host.updates[known..]
        .iter()
        .filter_map(|update| match update {
            Update::Event(event) => Some(*event),
            _ => None,
        });
    assert_eq!(played.collect::<Vec<_>>(), plan);
}

#[test]
fn planned_notes_know_what_the_listener_asked_for() {
    for command in [change_scene(), Command::StayLikeThis, Command::MoveOn] {
        let mut host = Host::new(sparse());
        host.play(20);
        host.tell(command);
        assert_goes_as_planned(&mut host);
        host.tell(change_scene());
        host.play(3);
        host.tell(Command::CancelSceneChange);
        assert_goes_as_planned(&mut host);
    }
}

#[test]
fn commands_that_make_no_sense_are_refused() {
    let mut session = Session::new(SEED, sparse(), None, false);
    let unknown = |controls| Command::ChangeScene {
        name: "Nowhere".to_owned(),
        controls,
    };
    let refused = [
        (unknown(None), CommandError::UnknownScene),
        (Command::CancelSceneChange, CommandError::NoSceneChange),
        (Command::StayLikeThis, CommandError::NotBegun),
        (Command::MoveOn, CommandError::NotBegun),
    ];
    for (command, reason) in refused {
        assert_eq!(session.execute(command), Err(reason));
    }
    let empty = ControlChange::Instruments {
        element: Element::Drone,
        allowed: [].into_iter().collect(),
    };
    assert!(session.execute(unknown(Some(vec![empty]))).is_err());
    let everyday = Command::ChangeScene {
        name: "Everyday".to_owned(),
        controls: None,
    };
    session.execute(everyday).expect("a scene of the engine");
    for _ in 0..SECOND {
        session.render();
    }
    session.execute(Command::StayLikeThis).expect("a moment");
}
