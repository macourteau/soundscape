//! Seeks to the earliest moment of a timeline that is older than the hour that is kept.
//!
//! Playback goes on while the listener is asked something, so the hour does as well. What leads to
//! the target has to stay until playback is there and has left it behind.

mod common;

use std::sync::LazyLock;

use common::{FADED, Host, brightness, level, seconds, sparse, tempo};
use soundscape_engine::{Composition, element::Element, scenes::Controls, time::SampleTime};
use soundscape_session::{SeekChoice, Update};

/// Only the bells, which take the least time to render.
fn bells() -> Controls {
    let mut controls = sparse();
    for element in [Element::Drone, Element::Bass] {
        controls.apply(level(element, 0)).expect("a valid change");
    }
    controls
}

/// A little more than an hour, with a change near its end.
static PLAYED: LazyLock<Host> = LazyLock::new(|| {
    let mut host = Host::new(bells());
    host.play(61 * 60);
    host.set(tempo(90));
    host.play(60);
    host
});

fn earliest(host: &Host) -> SampleTime {
    host.last(|update| match update {
        Update::Reach(reach) => Some(reach.earliest),
        _ => None,
    })
}

/// Checks that the listener can go on in every way from where playback is now.
fn assert_goes_on(host: &mut Host, what: &str) {
    let now = host.session.time();
    assert!(earliest(host) <= now, "{what}: earliest {:?} at {now:?}", earliest(host));

    let recipe = host.session.replay();
    let mut music = Composition::new(recipe.seed, bells());
    for logged in recipe.changes.iter().filter(|logged| logged.time < now) {
        music.advance(logged.time, &mut Vec::new());
        music.apply(logged.change).expect("a valid change");
    }
    music.advance(now, &mut Vec::new());
    assert!(music.snapshot() == host.session.composition().snapshot(), "{what}: the music");

    for time in [SampleTime(0), now] {
        let (engine, _) = host.session.approach(time).finish();
        assert!(engine.time() <= now, "{what}: an export from {time:?}");
    }
}

/// Goes on for a minute, so that everything is saved, and opens it again.
fn assert_can_be_opened(host: &mut Host, what: &str) {
    host.play(60);
    let mut opened = host.reopen();
    opened.play(1);
    assert_goes_on(&mut opened, &format!("{what}, opened"));
}

#[test]
fn listener_can_take_time_to_answer_at_the_earliest_moment() {
    for wait in [0, 15, 60] {
        for choice in [
            SeekChoice::ReplayChanges,
            SeekChoice::KeepCurrent,
            SeekChoice::RestoreEarlier,
        ] {
            let what = format!("{choice:?} after {wait} s");
            let mut host = PLAYED.reopen();
            host.play(FADED);
            host.seek(0);
            let target = earliest(&host);
            host.play(wait);
            host.choose(choice);
            host.play(1);
            assert_eq!(host.session.time(), target + seconds(1).0, "{what}");
            assert_goes_on(&mut host, &what);

            // Again, from a moment that is itself hardly later than the earliest one.
            host.play(FADED);
            host.seek_hidden(0);
            host.play(FADED);
            assert_goes_on(&mut host, &format!("{what}, and again"));
            assert_can_be_opened(&mut host, &what);
        }
    }
}

#[test]
fn seek_to_a_branch_that_was_left_meanwhile_finds_what_leads_there() {
    let mut host = PLAYED.reopen();
    host.play(FADED);
    host.seek(0);
    host.play(60);
    host.choose(SeekChoice::ReplayChanges);
    host.play(2 * FADED);
    let later = host.session.time() + seconds(20).0;
    host.seek(later.0 / seconds(1).0);
    host.play(1);
    // From here on playback is on a branch of its own. The target is on the one before.
    host.set(brightness(900));
    host.play(30);
    host.choose(SeekChoice::ReplayChanges);
    host.play(1);
    assert_goes_on(&mut host, "on the branch before");
    assert_can_be_opened(&mut host, "on the branch before");
}
