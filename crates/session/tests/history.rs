//! Saving, opening again, and what the page is told.

mod common;

use std::sync::LazyLock;

use common::{FADED, Host, SECOND, brightness, level, seconds, sparse, tempo};
use soundscape_engine::{
    audio::StereoBlock,
    element::Element,
    event::TimedEvent,
    instruments::InstrumentSet,
    scenes::{Change, ControlChange},
    time::SampleTime,
};
use soundscape_session::{Command, CommandError, SeekChoice, Session, Timeline, Update, Work};

/// Two minutes of music. The drone goes off at 30 seconds.
static PLAYED: LazyLock<Host> = LazyLock::new(|| {
    let mut host = Host::new(sparse());
    host.play(30);
    host.set(level(Element::Drone, 0));
    host.play(90);
    host
});

/// What changed in them.
fn changes() -> [(SampleTime, ControlChange); 1] {
    [(seconds(30), level(Element::Drone, 0))]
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

#[test]
fn opened_timeline_goes_on_with_the_same_music_and_can_be_sought() {
    let mut opened = PLAYED.reopen();
    assert_eq!(opened.session.time(), seconds(120));
    let recorded = timeline(&opened);
    assert_eq!(recorded.end, seconds(120));
    assert_eq!(recorded.events, events(&PLAYED));
    assert_eq!((recorded.changes.len(), recorded.levels.len()), (1, 120));

    opened.play(FADED);
    opened.assert_plays_like(sparse(), &changes(), 10);

    for second in [28, 63, 95] {
        opened.seek_hidden(second);
        opened.play(FADED);
        assert_eq!(opened.session.time(), seconds(second + FADED as u64));
        opened.assert_plays_like(sparse(), &changes(), 10);
    }
}

#[test]
fn opened_timeline_fades_in_once_its_sound_is_prepared() {
    let mut opened = PLAYED.reopen();
    // The same sound without the fade.
    let (mut engine, _) = opened.session.approach(seconds(120)).finish();
    let mut steps = 0;
    while opened.step() == Work::More {
        steps += 1;
    }
    assert!(steps >= 10 * SECOND, "{steps} steps");
    assert_eq!(opened.session.time(), seconds(120));
    assert_eq!(opened.step(), Work::Done, "it says once that it is ready");

    let heard = opened.play(FADED + 1);
    let whole: Vec<_> = heard.iter().map(|_| engine.render().clone()).collect();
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

    // Whoever does not wait gets the same.
    assert_eq!(PLAYED.reopen().play_blocks(SECOND), heard[..SECOND]);
}

#[test]
fn listener_can_act_before_an_opened_timeline_is_ready() {
    let mut opened = PLAYED.reopen();
    opened.step();
    opened.set(brightness(900));
    opened.seek(70);
    opened.play(FADED);
    assert_eq!(opened.session.time(), seconds(124), "it still asks");
    opened.choose(SeekChoice::ReplayChanges);
    opened.play(FADED);
    assert_eq!(opened.session.time(), seconds(74));
    let all = [changes()[0], (seconds(120), brightness(900))];
    opened.assert_plays_like(sparse(), &all, 10);
}

#[test]
fn seek_is_still_open_to_return_and_choice_after_opening() {
    let mut host = Host::new(sparse());
    host.play(40);
    host.set(tempo(90));
    host.play(25);
    host.seek_hidden(35);
    host.play(3);
    host.set(brightness(900));
    host.play(22);
    let mut opened = host.reopen();
    assert_eq!(opened.session.time(), seconds(60));
    let mut chosen = host.reopen();

    opened.tell(Command::Return);
    opened.work();
    opened.play(2 * FADED);
    opened.assert_plays_like(sparse(), &[(seconds(40), tempo(90))], 3);

    chosen.choose(SeekChoice::RestoreEarlier);
    chosen.play(FADED);
    let changes = [
        (seconds(38), brightness(900)),
        (seconds(40), tempo(90)),
        (seconds(60), tempo(60)),
    ];
    chosen.assert_plays_like(sparse(), &changes, 3);
}

#[test]
fn damaged_save_is_refused() {
    let save = PLAYED.saved.clone().expect("a save");
    assert!(Session::open(&save.history[..save.history.len() / 2]).is_err());
}

#[test]
fn nothing_is_saved_once_that_has_failed() {
    let mut host = PLAYED.reopen();
    host.session.stop_saving();
    host.play(61);
    assert!(host.saved.is_none());
    assert!(!host.last(|update| match update {
        Update::Reach(reach) => Some(reach.saved),
        _ => None,
    }));
}

#[test]
fn settings_are_saved_as_changes_that_another_build_can_apply() {
    let mut other = Host::new(sparse());
    let save = PLAYED.saved.clone().expect("a save");
    for change in save.settings {
        other.set(change);
    }
    let off = level(Element::Drone, 0);
    let controls = |host: &Host| {
        let changes = |update: &Update| match update {
            Update::Controls(changes) => changes.contains(&off),
            _ => false,
        };
        host.updates.iter().any(changes)
    };
    assert!(controls(&PLAYED) && controls(&other));
}

#[test]
fn notes_go_as_planned_until_a_control_changes_them() {
    let mut host = Host::new(sparse());
    host.play(10);
    host.assert_goes_as_planned();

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
    host.assert_goes_as_planned();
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

    // An export that begins with a change has it too.
    let (_, changes) = host.session.approach(seconds(12)).finish();
    let times: Vec<_> = changes.iter().map(|logged| logged.time).collect();
    assert_eq!(times, [seconds(12)]);

    let (mut engine, changes) = host.session.approach(seconds(5)).finish();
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
