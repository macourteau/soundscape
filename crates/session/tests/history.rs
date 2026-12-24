//! Saving, opening again, reading snapshots back, and what the page is told.

mod common;

use common::{FADED, Host, SECOND, SEED, UNCHANGED, brightness, level, seconds, sparse, tempo};
use soundscape_engine::{
    Snapshot,
    audio::StereoBlock,
    element::Element,
    event::{Event, TimedEvent},
    instruments::InstrumentSet,
    scenes::{Change, ControlChange},
};
use soundscape_session::{
    Command, CommandError, Reach, SeekChoice, Session, SnapshotId, Step, Timeline, Update, Work,
};

/// Opens what was saved last, as after the page was closed.
fn reopen(host: &Host) -> Host {
    let mut opened = Host::of(host.storage.open());
    opened.storage = host.storage.clone();
    opened
}

fn timeline(host: &Host) -> Timeline {
    host.last(|update| match update {
        Update::Timeline(timeline) => Some(timeline.clone()),
        _ => None,
    })
}

fn events(host: &Host) -> Vec<TimedEvent> {
    let event = |update: &Update| match update {
        Update::Event(event) => Some(*event),
        _ => None,
    };
    host.updates.iter().filter_map(event).collect()
}

fn reach(host: &Host) -> Reach {
    host.last(|update| match update {
        Update::Reach(reach) => Some(*reach),
        _ => None,
    })
}

#[test]
fn opened_timeline_continues_exactly_and_can_be_sought() {
    let mut host = Host::new(sparse());
    host.play(30);
    host.set(level(Element::Drone, 0));
    host.play(35);
    let mut opened = reopen(&host);
    assert_eq!(opened.session.time(), seconds(60));
    let recorded = timeline(&opened);
    assert_eq!(recorded.end, seconds(60));
    let before: Vec<_> = events(&host)
        .into_iter()
        .filter(|e| e.time < seconds(60))
        .collect();
    assert_eq!(recorded.events, before);
    assert_eq!((recorded.changes.len(), recorded.levels.len()), (1, 60));

    let changes = [(seconds(30), level(Element::Drone, 0))];
    opened.play(FADED);
    opened.assert_sounds_like(sparse(), &changes, 6);

    opened.seek(28);
    opened.choose(SeekChoice::ReplayChanges);
    opened.play(FADED);
    opened.assert_sounds_like(sparse(), &changes, 6);
}

#[test]
fn opened_timeline_fades_in() {
    let mut host = Host::new(sparse());
    host.play(60);
    let mut opened = reopen(&host);
    let mut engine = common::engine_at(sparse(), UNCHANGED, seconds(60));
    let heard = opened.play(FADED + 1);
    let whole: Vec<_> = heard
        .iter()
        .map(|_| common::play_block(&mut engine, UNCHANGED).0)
        .collect();
    let share = |second: usize| {
        let peak = |blocks: &[StereoBlock]| {
            let blocks = &blocks[second * SECOND / 2..][..SECOND / 4];
            blocks.iter().map(StereoBlock::peak).fold(0.0, f32::max)
        };
        peak(&heard) / peak(&whole)
    };
    let halves = [0, 2, 4, 6, 8].map(share);
    assert!(halves[0] < 0.02, "it begins in silence: {halves:?}");
    assert!((0.3..0.7).contains(&halves[2]), "half way: {halves:?}");
    assert!(halves.is_sorted(), "{halves:?}");
    assert_eq!(heard[FADED * SECOND..], whole[FADED * SECOND..]);
}

#[test]
fn seek_is_still_open_to_return_and_choice_after_opening() {
    let mut host = Host::new(sparse());
    host.play(40);
    host.set(tempo(90));
    host.play(40);
    host.seek_hidden(35);
    host.play(3);
    host.set(brightness(900));
    host.play(25);
    let mut opened = reopen(&host);
    assert_eq!(opened.session.time(), seconds(60));
    let mut chosen = reopen(&host);

    opened.tell(Command::Return);
    opened.work();
    opened.play(2 * FADED);
    opened.assert_sounds_like(sparse(), &[(seconds(40), tempo(90))], 3);

    chosen.choose(SeekChoice::RestoreEarlier);
    chosen.play(FADED);
    let changes = [
        (seconds(38), brightness(900)),
        (seconds(40), tempo(90)),
        (seconds(60), tempo(60)),
    ];
    chosen.assert_sounds_like(sparse(), &changes, 3);
}

/// Two minutes of music, opened again, so that nothing is in memory.
fn opened_after_two_minutes() -> Host {
    let mut host = Host::new(sparse());
    host.play(2 * 60);
    let mut opened = reopen(&host);
    opened.play(FADED);
    opened
}

/// Asks for a moment and returns the snapshot that has to be read for it.
fn wanted_for(host: &mut Host, second: u64) -> SnapshotId {
    host.seek(second);
    let Work::Load(id) = host.session.work() else {
        panic!("the snapshot is in memory");
    };
    id
}

#[test]
fn old_moments_are_read_from_storage() {
    let mut host = opened_after_two_minutes();
    let id = wanted_for(&mut host, 63);
    assert!(!host.session.has_work(), "it waits for the snapshot");
    assert_eq!(host.session.work(), Work::Done);
    host.play(FADED);
    assert_eq!(host.session.time(), seconds(128), "playback goes on");
    host.session.supply(id, host.storage.snapshots.get(&id));
    host.work();
    host.play(FADED);
    host.assert_sounds_like(sparse(), UNCHANGED, 3);
}

#[test]
fn snapshot_that_cannot_be_read_is_replaced_by_an_earlier_one() {
    for damaged in [None, Some(Snapshot::from_bytes(vec![1]))] {
        let mut host = opened_after_two_minutes();
        let id = wanted_for(&mut host, 63);
        host.session.supply(id, damaged.as_ref());
        host.work();
        host.play(FADED);
        assert_eq!(host.session.time(), seconds(67));
        host.assert_sounds_like(sparse(), UNCHANGED, 1);
    }
}

#[test]
fn nothing_goes_on_from_a_snapshot_that_cannot_be_read() {
    for damaged in [None, Some(Snapshot::from_bytes(vec![1]))] {
        let mut host = opened_after_two_minutes();
        let id = wanted_for(&mut host, 63);
        host.session.supply(id, damaged.as_ref());
        host.storage.snapshots.remove(&id);
        host.storage
            .snapshots
            .extend(damaged.map(|damaged| (id, damaged)));
        // Playback passes the moment of that snapshot, which is one to save at.
        host.seek(55);
        host.play(8);
        assert_eq!(host.session.time(), seconds(63));
        assert_eq!(reopen(&host).session.time(), seconds(120));
        // Nor is it read again.
        assert_ne!(wanted_for(&mut host, 63), id);
    }
}

#[test]
fn seek_fails_without_any_snapshot() {
    let mut host = opened_after_two_minutes();
    host.storage.snapshots.clear();
    host.seek(63);
    host.work();
    assert!(host.updates.contains(&Update::SeekFailed));
    host.play(1);
    assert_eq!(host.session.time(), seconds(125));
}

#[test]
fn without_storage_five_minutes_remain_and_begin_with_what_was_in_force() {
    let mut host = Host::of(Session::new(SEED, sparse(), None, false));
    host.play(5);
    host.set(brightness(900));
    host.play(6 * 60 - 5);
    assert!(host.storage.last.is_none());
    let start = seconds(60);
    let expected = Reach {
        earliest: start,
        saved: false,
    };
    assert_eq!(reach(&host), expected);
    host.seek(0);
    host.work();
    host.play(FADED);
    assert_eq!(host.session.time(), seconds(64));

    // After a change, going back brings the whole earlier branch to the page.
    host.set(tempo(90));
    host.tell(Command::Return);
    host.work();
    host.play(1);
    let recorded = timeline(&host);
    let old: Vec<_> = recorded.events.iter().filter(|e| e.time < start).collect();
    let count = |kind: fn(&Event) -> bool| old.iter().filter(|e| kind(&e.event)).count();
    assert_eq!(count(|e| matches!(e, Event::Tempo(_))), 1);
    assert_eq!(count(|e| matches!(e, Event::Harmony(_))), 1);
    assert!(
        count(|e| matches!(e, Event::NoteOn(_))) >= 1,
        "the drone is held"
    );
    assert_eq!(count(|e| matches!(e, Event::NoteOff { .. })), 0);
    assert_eq!(
        recorded.changes,
        [],
        "the page only hears of what can be reached"
    );
}

#[test]
fn damaged_save_is_refused() {
    let mut host = Host::new(sparse());
    host.play(1);
    let save = host.storage.last.clone().expect("a save");
    let position = &host.storage.snapshots[&save.position];
    let half = &save.history[..save.history.len() / 2];
    assert!(Session::open(half, position).is_err());
    assert!(Session::open(&save.history, &Snapshot::from_bytes(vec![1])).is_err());
}

#[test]
fn settings_are_saved_as_changes_that_another_build_can_apply() {
    let mut host = Host::new(sparse());
    host.set(tempo(90));
    host.play(60);
    let mut other = Host::new(sparse());
    for change in host.storage.last.clone().expect("a save").settings {
        other.set(change);
    }
    let controls = |host: &Host| {
        let changes = |update: &Update| match update {
            Update::Controls(changes) => changes.contains(&tempo(90)),
            _ => false,
        };
        host.updates.iter().any(changes)
    };
    assert!(controls(&host) && controls(&other));
}

/// The events that the page should expect now, put together from what it was told.
fn planned(host: &Host) -> Vec<TimedEvent> {
    let mut plan: Vec<TimedEvent> = Vec::new();
    for update in &host.updates {
        match update {
            Update::Planned { from, events } => {
                plan.retain(|timed| timed.time < *from);
                plan.extend(events);
            }
            Update::Cut(time) => plan.retain(|timed| timed.time < *time),
            Update::Timeline(_) => plan.clear(),
            _ => {}
        }
    }
    plan.retain(|timed| timed.time >= host.session.time());
    plan
}

/// Checks that what was planned is what happens in the next 15 seconds.
fn assert_goes_as_planned(host: &mut Host) {
    let plan = planned(host);
    assert!(
        plan.iter()
            .any(|timed| matches!(timed.event, Event::NoteOn(_)))
    );
    host.updates.clear();
    host.play(15);
    assert_eq!(events(host), plan);
}

#[test]
fn notes_go_as_planned_until_a_control_changes_them() {
    let mut host = Host::new(sparse());
    host.play(10);
    assert_goes_as_planned(&mut host);

    // Many changes that no note depends on are no news.
    host.updates.clear();
    for value in 0..50 {
        host.set(brightness(value));
        host.work();
    }
    let news = |host: &Host| {
        let planned = |update: &&Update| matches!(update, Update::Planned { .. });
        host.updates.iter().filter(planned).count()
    };
    assert_eq!(news(&host), 0);
    // Several changes before there is time to plan are answered together.
    for bpm in 70..90 {
        host.set(tempo(bpm));
    }
    host.work();
    assert_eq!(news(&host), 1);
}

#[test]
fn plan_includes_changes_that_wait_to_be_replayed() {
    let mut host = Host::new(sparse());
    host.play(12);
    host.set(tempo(90));
    host.play(4);
    host.seek(5);
    host.choose(SeekChoice::ReplayChanges);
    host.work();
    host.play(1);
    host.set(level(Element::Bells, 0));
    host.work();
    assert_goes_as_planned(&mut host);
}

#[test]
fn page_is_told_the_controls_in_force() {
    let mut host = Host::new(sparse());
    host.play(5);
    host.set(tempo(90));
    host.play(5);
    host.seek(2);
    host.choose(SeekChoice::ReplayChanges);
    host.updates.clear();
    host.play(5);
    let controls: Vec<_> = host
        .updates
        .iter()
        .filter_map(|update| match update {
            Update::Controls(changes) => Some(&changes[..]),
            _ => None,
        })
        .collect();
    assert_eq!(controls, [&[tempo(60)][..], &[tempo(90)]]);
}

#[test]
fn invalid_command_changes_nothing() {
    let mut host = Host::new(sparse());
    let mut untouched = Host::new(sparse());
    let command = Command::SetControl(ControlChange::Instruments {
        element: Element::Drone,
        allowed: InstrumentSet::default(),
    });
    assert!(matches!(
        host.session.execute(command),
        Err(CommandError::Control(_))
    ));
    assert_eq!(host.play(1), untouched.play(1));
    assert_eq!(host.updates, untouched.updates);
}

#[test]
fn engine_for_an_export_follows_the_timeline_as_shown() {
    let mut host = Host::new(sparse());
    host.play(12);
    host.set(level(Element::Drone, 0));
    host.play(8);
    host.set(tempo(90));
    host.play(5);
    host.seek(15);
    host.choose(SeekChoice::RestoreEarlier);
    host.play(20);

    let mut approach = host.session.approach(seconds(5));
    while host.session.step_towards(&mut approach) != Step::Arrived {}
    let (mut engine, changes) = approach.finish().expect("it has arrived");
    let changes: Vec<_> = changes.iter().map(|c| (c.time, c.change)).collect();
    let shown = [(seconds(12), Change::Set(level(Element::Drone, 0)))];
    let mut expected = common::engine_at(sparse(), &shown, seconds(5));
    assert_eq!(changes, shown);
    for _ in 0..20 * SECOND {
        assert_eq!(
            common::play_block(&mut engine, &changes),
            common::play_block(&mut expected, &shown)
        );
    }
}
