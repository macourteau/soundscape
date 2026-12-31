//! What is heard after each kind of seek, sample by sample.

mod common;

use common::{
    FADED, Host, SECOND, UNCHANGED, brightness, level, music_at, performer_at, performer_of,
    play_block, play_until, power, seconds, set_at, sparse, tempo,
};
use soundscape_engine::{
    Composition,
    audio::{BLOCK, Gain, StereoBlock},
    element::Element,
    event::{Event, TimedEvent},
    instruments::MORPH,
    scenes::{Change, ControlChange, Scene},
    time::SampleTime,
};
use soundscape_session::{Command, CommandError, Offer, SeekChoice, Session, Update, Work};
use soundscape_sound::Quality;

const DRONE_OFF: u16 = 0;

/// Plays 30 seconds. The drone goes off at 12 seconds and the tempo rises at 20.
fn host_with_changes() -> Host {
    let mut host = Host::new(sparse());
    host.play(12);
    host.set(level(Element::Drone, DRONE_OFF));
    host.play(8);
    host.set(tempo(90));
    host.play(10);
    host
}

fn offer(host: &Host) -> Option<Offer> {
    host.last(|update| match update {
        Update::Offer(offer) => Some(*offer),
        _ => None,
    })
}

fn cuts(host: &Host) -> Vec<SampleTime> {
    let cut = |update: &Update| match update {
        Update::Cut(time) => Some(*time),
        _ => None,
    };
    host.updates.iter().filter_map(cut).collect()
}

#[test]
fn seek_without_changes_starts_at_once_and_repeats_what_was_heard() {
    let mut host = Host::new(sparse());
    host.play(25);
    host.updates.clear();
    host.seek(7);
    host.work();
    host.play_blocks(1);
    assert_eq!(host.session.time().0, seconds(7).0 + 128, "there at once");
    host.play(1);
    host.assert_sounds_like(sparse(), UNCHANGED, 20);
    assert_eq!(cuts(&host), []);
    // Everything up to the point the seek started from was known to the page.
    let events = |update: &Update| match update {
        Update::Event(event) => Some(event.time),
        _ => None,
    };
    assert!(
        host.updates
            .iter()
            .filter_map(events)
            .all(|time| time >= seconds(25))
    );
}

#[test]
fn playback_goes_on_unchanged_until_the_seek_is_ready() {
    let mut host = host_with_changes();
    let changes = [
        (set_at(12), level(Element::Drone, DRONE_OFF)),
        (set_at(20), tempo(90)),
    ];
    let mut expected = performer_at(sparse(), &changes, seconds(30));
    let mut check = |host: &mut Host, blocks| {
        for heard in host.play_blocks(blocks) {
            assert_eq!(heard, play_block(&mut expected, &changes).0);
        }
    };
    host.seek(8);
    // The question is open, and the target is prepared meanwhile.
    host.work();
    check(&mut host, SECOND);
    // Nothing is prepared after a new seek.
    host.seek(5);
    host.choose(SeekChoice::ReplayChanges);
    check(&mut host, SECOND);
    host.step();
    check(&mut host, 1);
}

#[test]
fn replay_makes_the_same_changes_at_the_same_moments() {
    let mut host = host_with_changes();
    host.seek(8);
    host.choose(SeekChoice::ReplayChanges);
    host.play(FADED);
    let changes = [
        (set_at(12), level(Element::Drone, DRONE_OFF)),
        (set_at(20), tempo(90)),
    ];
    host.assert_sounds_like(sparse(), &changes, 12);
    assert_eq!(cuts(&host), [], "a replay stays on its branch");
}

#[test]
fn control_that_changed_twice_is_replayed_twice() {
    let mut host = Host::new(sparse());
    let changes = [(set_at(4), tempo(90)), (set_at(6), tempo(50))];
    host.play(4);
    host.tell(Command::SetPaused(true));
    host.set(tempo(100));
    host.set(tempo(90));
    host.tell(Command::SetPaused(false));
    host.play(2);
    host.set(tempo(50));
    host.play(4);
    host.seek(3);
    host.choose(SeekChoice::ReplayChanges);
    host.play(FADED);
    host.assert_sounds_like(sparse(), &changes, 2);
    let logged = host.session.approach(seconds(0)).finish().changes;
    let logged: Vec<_> = logged.iter().map(|c| (c.time, c.change)).collect();
    let once_each = changes.map(|(time, change)| (time, Change::Set(change)));
    assert_eq!(
        logged, once_each,
        "what was replaced before it was heard is gone"
    );
}

#[test]
fn keeping_the_current_settings_applies_them_at_the_target() {
    let mut host = host_with_changes();
    host.seek(8);
    host.choose(SeekChoice::KeepCurrent);
    host.play(FADED);
    let changes = [
        (set_at(8), level(Element::Drone, DRONE_OFF)),
        (set_at(8), tempo(90)),
    ];
    host.assert_sounds_like(sparse(), &changes, 3);
    assert_eq!(cuts(&host), [set_at(8)]);
}

#[test]
fn earlier_settings_are_restored_and_held() {
    let mut host = host_with_changes();
    host.seek(15);
    host.choose(SeekChoice::RestoreEarlier);
    host.play(FADED);
    let changes = [(set_at(12), level(Element::Drone, DRONE_OFF))];
    host.assert_sounds_like(sparse(), &changes, 3);
    assert_eq!(cuts(&host), [set_at(15)]);
}

#[test]
fn control_changed_during_a_replay_stops_only_its_own_replay() {
    let mut host = host_with_changes();
    host.seek(8);
    host.choose(SeekChoice::ReplayChanges);
    host.play(2);
    host.set(tempo(45));
    host.play(2);
    let changes = [
        (set_at(10), tempo(45)),
        (set_at(12), level(Element::Drone, DRONE_OFF)),
    ];
    host.assert_sounds_like(sparse(), &changes, 3);
    assert_eq!(cuts(&host), [set_at(10)], "one branch for one seek");
}

#[test]
fn second_seek_after_a_change_during_replay_goes_along_the_newer_branch() {
    let mut host = host_with_changes();
    host.seek(8);
    host.choose(SeekChoice::ReplayChanges);
    host.play(2);
    host.set(tempo(45));
    host.play(5);
    host.seek(9);
    host.choose(SeekChoice::ReplayChanges);
    host.play(FADED);
    let changes = [
        (set_at(10), tempo(45)),
        (set_at(12), level(Element::Drone, DRONE_OFF)),
    ];
    host.assert_sounds_like(sparse(), &changes, 3);
}

#[test]
fn change_after_the_choice_holds_at_the_target() {
    for (choice, others) in [
        (
            SeekChoice::ReplayChanges,
            vec![(set_at(12), level(Element::Drone, DRONE_OFF))],
        ),
        (SeekChoice::RestoreEarlier, vec![]),
        (
            SeekChoice::KeepCurrent,
            vec![(set_at(8), level(Element::Drone, DRONE_OFF))],
        ),
    ] {
        let mut host = host_with_changes();
        host.seek(8);
        host.choose(choice);
        host.set(tempo(45));
        host.play(FADED);
        let changes = [&[(set_at(8), tempo(45))], &others[..]].concat();
        host.assert_sounds_like(sparse(), &changes, 3);
        assert_eq!(cuts(&host), [set_at(8)]);
    }
}

/// The music that is written next begins at the target then, and the seek may have written it already.
#[test]
fn change_just_before_the_target_of_a_seek_holds_from_there() {
    // In the middle of the timeline, and at its end.
    for target in [seconds(12), seconds(20)] {
        for is_chosen in [false, true] {
            let mut host = Host::new(sparse());
            host.play(10);
            host.set(tempo(90));
            host.play(10);
            host.seek(8);
            host.choose(SeekChoice::ReplayChanges);
            host.play(1);
            // The change of the tempo is ahead, so this one asks.
            host.tell(Command::Seek {
                to: target,
                hidden: false,
            });
            while host.session.time() + (BLOCK as u64) < target {
                host.play_blocks(1);
            }
            host.work();
            if is_chosen {
                host.choose(SeekChoice::ReplayChanges);
            }
            host.set(tempo(50));
            if !is_chosen {
                host.choose(SeekChoice::ReplayChanges);
            }
            host.play(FADED);
            host.assert_follows_its_log();
        }
    }
}

#[test]
fn return_goes_back_to_where_the_seek_started() {
    let original = [
        (set_at(12), level(Element::Drone, DRONE_OFF)),
        (set_at(20), tempo(90)),
    ];
    for depart in [false, true] {
        let mut host = host_with_changes();
        host.seek(8);
        host.choose(SeekChoice::ReplayChanges);
        host.play(3);
        if depart {
            host.set(tempo(45));
        }
        host.play(FADED);
        let origin = seconds(30);
        let expected = Offer {
            origin,
            choices: false,
        };
        assert_eq!(offer(&host), Some(expected));
        host.tell(Command::Return);
        host.work();
        host.play_blocks(1);
        assert_eq!(host.session.time().0, origin.0 + 128);
        host.play(FADED);
        host.assert_plays_like(sparse(), &original, 3);
        assert_eq!(offer(&host), None);
        assert_eq!(
            host.session.execute(Command::Return),
            Err(CommandError::NoReturn)
        );
    }
}

#[test]
fn seek_in_a_hidden_tab_replays_and_can_be_chosen_differently() {
    let drone_off = level(Element::Drone, DRONE_OFF);
    let drone_on = ControlChange::Level {
        element: Element::Drone,
        range: sparse().levels[Element::Drone],
    };
    for (choice, expected) in [
        // The settings from before the seek, except the brightness that was changed since.
        (
            SeekChoice::KeepCurrent,
            vec![(set_at(13), brightness(900)), (set_at(14), tempo(90))],
        ),
        (
            SeekChoice::RestoreEarlier,
            vec![(set_at(13), brightness(900)), (set_at(14), drone_on)],
        ),
        (
            SeekChoice::ReplayChanges,
            vec![(set_at(13), brightness(900)), (set_at(20), tempo(90))],
        ),
    ] {
        let mut host = host_with_changes();
        host.seek_hidden(8);
        host.play(5);
        assert!(offer(&host).is_some_and(|offer| offer.choices));
        host.set(brightness(900));
        host.play(1);
        host.choose(choice);
        assert!(offer(&host).is_some_and(|offer| !offer.choices));
        let changes = [&[(set_at(12), drone_off)], &expected[..]].concat();
        host.assert_sounds_like(sparse(), &changes, 3);
        assert_eq!(cuts(&host), [set_at(13)], "one branch for one seek");
    }
}

#[test]
fn offers_end_when_playback_catches_up() {
    let mut host = host_with_changes();
    host.seek_hidden(26);
    host.play(1);
    let only_return = Offer {
        origin: seconds(30),
        choices: false,
    };
    assert_eq!(offer(&host), Some(only_return), "no change to choose about");
    host.seek_hidden(18);
    host.play(6);
    assert!(offer(&host).is_some_and(|offer| offer.choices));
    host.play(8);
    assert_eq!(offer(&host), None);
    for command in [
        Command::Choose(SeekChoice::KeepCurrent),
        Command::Return,
        Command::CancelSeek,
    ] {
        assert!(host.session.execute(command).is_err());
    }
}

#[test]
fn going_back_twice_keeps_the_first_starting_point() {
    let mut host = host_with_changes();
    host.seek_hidden(18);
    host.play(4);
    host.seek_hidden(6);
    host.play(4);
    let expected = Offer {
        origin: seconds(30),
        choices: true,
    };
    assert_eq!(offer(&host), Some(expected));
    host.choose(SeekChoice::KeepCurrent);
    let changes = [
        (set_at(10), level(Element::Drone, DRONE_OFF)),
        (set_at(10), tempo(90)),
    ];
    host.assert_sounds_like(sparse(), &changes, 3);
}

#[test]
fn seek_while_paused_waits_at_the_target() {
    let mut host = host_with_changes();
    host.tell(Command::SetPaused(true));
    host.set(brightness(100));
    host.seek(8);
    host.work();
    assert_eq!(host.session.time(), seconds(30), "the question is open");
    host.choose(SeekChoice::KeepCurrent);
    assert!(host.session.has_work());
    host.work();
    assert_eq!(host.session.time(), seconds(8));
    let dropped = host.last(|update| match update {
        Update::Moved { dropped, .. } => Some(*dropped),
        _ => None,
    });
    assert!(dropped);
    host.tell(Command::SetPaused(false));
    // No fade: nothing was heard.
    let changes = [
        (set_at(8), level(Element::Drone, DRONE_OFF)),
        (set_at(8), tempo(90)),
        (set_at(8), brightness(100)),
    ];
    host.assert_sounds_like(sparse(), &changes, 3);
}

#[test]
fn fade_passes_evenly_from_the_old_sound_to_the_new() {
    let mut host = host_with_changes();
    let changes = [
        (set_at(12), level(Element::Drone, DRONE_OFF)),
        (set_at(20), tempo(90)),
    ];
    let mut old = performer_at(sparse(), &changes, seconds(30));
    let mut new = performer_at(sparse(), &changes, seconds(8));
    host.seek(8);
    host.choose(SeekChoice::ReplayChanges);
    host.work();
    let distance = |a: &StereoBlock, b: &StereoBlock| {
        let mut difference = a.clone();
        difference.add(b, Gain::constant(-1.0));
        difference.peak()
    };
    for (index, heard) in host.play_blocks(FADED * SECOND).iter().enumerate() {
        let (old, _) = play_block(&mut old, &changes);
        let (new, _) = play_block(&mut new, &changes);
        if index == 0 {
            assert!(distance(heard, &old) < 1e-4, "it begins with the old sound");
        }
        if index == FADED * SECOND / 2 {
            let mut both = StereoBlock::SILENCE;
            both.add(&old, Gain::constant(0.5));
            both.add(&new, Gain::constant(0.5));
            assert!(both.peak() > 0.001);
            // Within a block the fade moves on by a thousandth.
            let step = distance(&old, &new) / 500.0;
            assert!(distance(heard, &both) < step, "both are heard half way");
        }
    }
}

#[test]
fn seek_during_a_seek_replaces_it_and_waits_for_a_fade() {
    let mut host = host_with_changes();
    host.seek(8);
    host.choose(SeekChoice::RestoreEarlier);
    host.step();
    host.seek(4);
    host.choose(SeekChoice::ReplayChanges);
    host.play(1);
    assert_eq!(host.session.time(), seconds(5), "the first one was dropped");
    host.seek(2);
    host.choose(SeekChoice::ReplayChanges);
    host.play(3);
    assert_eq!(host.session.time(), seconds(8), "the fade goes on");
    host.play_blocks(1);
    assert_eq!(host.session.time().0, seconds(2).0 + 128);
    host.play(FADED);
    let changes = [
        (set_at(12), level(Element::Drone, DRONE_OFF)),
        (set_at(20), tempo(90)),
    ];
    host.assert_sounds_like(sparse(), &changes, 3);
}

#[test]
fn seek_forward_asks_about_changes_on_the_way() {
    let asks = |host: &Host| {
        host.last(|update| match update {
            Update::Seek(seek) => Some(seek.is_some_and(|seek| seek.asking)),
            _ => None,
        })
    };
    // The drone goes off and the tempo rises between here and there.
    let mut host = host_with_changes();
    host.seek(4);
    host.choose(SeekChoice::ReplayChanges);
    host.play(FADED);
    host.seek(25);
    assert!(asks(&host));
    host.choose(SeekChoice::RestoreEarlier);
    host.play(FADED);
    let changes = [
        (set_at(12), level(Element::Drone, DRONE_OFF)),
        (set_at(20), tempo(90)),
    ];
    host.assert_plays_like(sparse(), &changes, 3);

    let mut host = host_with_changes();
    host.seek(21);
    host.play(FADED);
    host.seek(28);
    assert!(!asks(&host), "both changes are in force already");
}

#[test]
fn change_during_a_seek_forward_starts_from_the_branch_it_went_to() {
    let mut host = host_with_changes();
    host.seek(2);
    host.choose(SeekChoice::ReplayChanges);
    host.play(FADED);
    // On to a moment in the recorded future, past the first logged change.
    host.seek(16);
    host.choose(SeekChoice::ReplayChanges);
    host.set(brightness(900));
    host.play(FADED);
    let changes = [
        (set_at(12), level(Element::Drone, DRONE_OFF)),
        (set_at(16), brightness(900)),
        (set_at(20), tempo(90)),
    ];
    host.assert_sounds_like(sparse(), &changes, 3);
    // The stretch before it is that branch as well, without the change that was heard meanwhile.
    host.seek(9);
    host.choose(SeekChoice::ReplayChanges);
    host.play(FADED);
    host.assert_sounds_like(sparse(), &changes, 3);
}

#[test]
fn return_works_even_if_playback_passes_its_target_before_it_is_ready() {
    let mut host = host_with_changes();
    host.seek(25);
    host.play(3);
    host.set(brightness(900));
    host.play(1);
    host.tell(Command::Return);
    host.play_blocks(2 * SECOND);
    assert_eq!(host.session.time(), seconds(31));
    host.work();
    host.play(FADED);
    assert_eq!(host.session.time(), seconds(34));
    let changes = [
        (set_at(12), level(Element::Drone, DRONE_OFF)),
        (set_at(20), tempo(90)),
    ];
    host.assert_plays_like(sparse(), &changes, 3);
    // The whole branch is back, not only its sound.
    host.seek(26);
    host.play(FADED);
    assert_eq!(host.session.time(), seconds(30), "nothing changed since");
    host.assert_plays_like(sparse(), &changes, 3);
}

#[test]
fn return_ends_when_playback_gets_there_by_itself() {
    let mut host = host_with_changes();
    host.seek(27);
    host.work();
    host.play_blocks(2 * SECOND);
    // There is no time to prepare it.
    host.tell(Command::Return);
    host.play_blocks(2 * SECOND);
    let seek = host.last(|update| match update {
        Update::Seek(seek) => Some(*seek),
        _ => None,
    });
    assert_eq!(seek, None);
    host.play(1);
    assert_eq!(host.session.time(), seconds(32), "playback goes on");
}

#[test]
fn seek_to_another_moment_outlives_the_return() {
    let mut host = host_with_changes();
    host.seek(27);
    host.work();
    host.play_blocks(2 * SECOND);
    host.seek(22);
    host.play_blocks(2 * SECOND);
    assert_eq!(host.session.time(), seconds(31));
    host.work();
    host.play_blocks(1);
    assert_eq!(host.session.time().0, seconds(22).0 + 128);
}

#[test]
fn seek_while_paused_leaves_nothing_of_a_fade() {
    let mut host = host_with_changes();
    host.seek(21);
    host.work();
    host.play_blocks(1);
    // The fade from 30 seconds has only begun.
    host.tell(Command::SetPaused(true));
    host.seek(25);
    host.work();
    host.tell(Command::SetPaused(false));
    // What a seek to 25 seconds plays silently begins at 10.
    let changes = [
        (set_at(12), level(Element::Drone, DRONE_OFF)),
        (set_at(20), tempo(90)),
    ];
    let music = music_at(sparse(), &changes, seconds(10));
    let performer = performer_of(music, &changes, Quality::Live);
    let mut performer = play_until(performer, &changes, seconds(25));
    for heard in host.play_blocks(2 * SECOND) {
        assert_eq!(heard, play_block(&mut performer, &changes).0);
    }
}

#[test]
fn cancelled_seek_leaves_playback_alone() {
    let mut host = host_with_changes();
    host.seek(8);
    host.work();
    host.tell(Command::CancelSeek);
    host.play(1);
    assert_eq!(host.session.time(), seconds(31));
    let seek = host.last(|update| match update {
        Update::Seek(seek) => Some(*seek),
        _ => None,
    });
    assert_eq!(seek, None);
}

#[test]
fn seek_outside_the_timeline_goes_to_its_closest_moment() {
    let mut host = Host::new(sparse());
    host.play(3);
    host.seek(500);
    host.work();
    host.play_blocks(1);
    assert_eq!(host.session.time().0, seconds(3).0 + 128);
    let to = SampleTime(1);
    let hidden = false;
    host.play(1);
    host.tell(Command::Seek { to, hidden });
    host.work();
    host.play_blocks(1);
    assert_eq!(host.session.time(), SampleTime(128));
}

#[test]
fn work_is_done_in_small_steps() {
    let mut host = Host::new(sparse());
    host.play(9);
    host.seek(6);
    let mut steps = 0;
    while host.step() == Work::More {
        steps += 1;
    }
    assert!(steps >= 6 * SECOND, "{steps} steps");
    assert!(!host.session.has_work());
}

/// The power of an element that plays alone, for a minute from the middle of its first morph on: when
/// playback gets there, and after a seek to that moment.
fn powers_in_a_morph(seed: u32, only: Element) -> [f64; 2] {
    const COMPARED: usize = 60;
    let mut controls = Scene::Everyday.controls();
    controls.temperature = 1000.try_into().expect("a valid amount");
    for element in Element::ALL.into_iter().filter(|element| *element != only) {
        controls.apply(level(element, 0)).expect("a valid change");
    }
    let mut music = Composition::new(seed, controls);
    let is_morph = |timed: &&TimedEvent| matches!(timed.event, Event::Instrument { element, gradual: true, .. } if element == only);
    let begins = loop {
        if let Some(morph) = music.write().events.iter().find(is_morph) {
            break morph.time;
        }
    };
    let middle = (begins + MORPH / 2).0 / seconds(1).0;
    let mut host = Host::of(Session::new(seed, controls, None, true));
    host.play(middle as usize + FADED);
    let before = power(&host.play(COMPARED));
    host.seek(middle);
    host.work();
    host.play(FADED);
    [before, power(&host.play(COMPARED))]
}

/// Each piece begins its notes again and swells in its own way, so one alone says little.
fn check_seeks_into_morphs(only: Element) {
    let pieces = [3, 4, 5].map(|seed| {
        let [before, after] = powers_in_a_morph(seed, only);
        10.0 * (after / before).log10()
    });
    let louder = pieces.iter().sum::<f64>() / 3.0;
    println!("{only:?}: {louder:+.2} dB, {pieces:+.2?}");
    assert!(louder.abs() < 1.0, "{only:?}: {louder:+.2} dB, {pieces:?}");
}

#[test]
fn a_drone_is_as_loud_after_a_seek_into_a_morph() {
    check_seeks_into_morphs(Element::Drone);
}

#[test]
fn pads_are_as_loud_after_a_seek_into_a_morph() {
    check_seeks_into_morphs(Element::Pads);
}
