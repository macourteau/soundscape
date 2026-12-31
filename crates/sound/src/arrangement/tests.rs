use std::collections::HashMap;

use soundscape_engine::{
    Music,
    audio::Rate,
    chance::Chance,
    event::Velocity,
    instruments::InstrumentSet,
    scenes::{Controls, Scene},
};
use tonemill::{graph::Owner, nodes::additive};

use super::*;
use crate::{
    direct::{Direct, own},
    stage::fixed,
};

/// The music of one element, told block by block, and what the core is told.
struct Part {
    arrangement: Arrangement,
    now: Transport,
    controls: Controls,
    /// All messages so far.
    messages: Vec<TimedMessage>,
}

impl Part {
    fn new() -> Self {
        Self::at_rate(Rate::CLOCK)
    }

    fn at_rate(rate: Rate) -> Self {
        Self::after(0, &[], rate)
    }

    /// Begins so many blocks after the start of the music, where these events are in force.
    fn after(blocks: u64, events: &[TimedEvent], rate: Rate) -> Self {
        let controls = Scene::Everyday.controls();
        let start = Transport::start(controls.tempo);
        let now = (0..blocks).fold(start, |now, _| now.after_block());
        let clock = Clock::new(now.time(), rate);
        let mut arrangement = Arrangement::new(clock, now, Chance::new(1), &controls, events);
        let messages = std::iter::from_fn(|| arrangement.next_before(u64::MAX)).collect();
        Self {
            arrangement,
            now,
            controls,
            messages,
        }
    }

    /// Goes on for a block with these events at its start.
    fn block(&mut self, events: &[Event]) {
        self.block_with(0, events);
    }

    /// Goes on for a block with these events at one of its ticks.
    fn block_with(&mut self, tick: u64, events: &[Event]) {
        let time = self.now.time() + tick;
        let events: Vec<_> = events
            .iter()
            .map(|&event| TimedEvent { time, event })
            .collect();
        self.arrangement.follow(&WrittenBlock {
            start: self.now,
            events: &events,
            controls: self.controls,
        });
        self.now = self.now.after_block();
        self.messages.extend(std::iter::from_fn(|| {
            self.arrangement.next_before(u64::MAX)
        }));
    }

    /// Goes on without events for some seconds.
    fn wait(&mut self, seconds: u64) {
        (0..seconds * SECOND / BLOCK as u64).for_each(|_| self.block(&[]));
    }

    /// The nodes that are in the graph, in the order in which they came.
    fn nodes(&self) -> Vec<NodeId> {
        let mut nodes = Vec::new();
        for message in &self.messages {
            let Message::Edit(changes) = &message.message else {
                continue;
            };
            for change in changes {
                match change {
                    Change::AddNode { id, .. } => nodes.push(*id),
                    Change::RemoveNode { id } => nodes.retain(|node| node != id),
                    _ => {}
                }
            }
        }
        nodes
    }

    /// The edges that were added, each with the nodes at its ends.
    fn edges(&self) -> Vec<(EdgeId, [NodeId; 2])> {
        let changes = self.messages.iter().flat_map(|timed| match &timed.message {
            Message::Edit(changes) => &changes[..],
            _ => &[],
        });
        let edges = changes.filter_map(|change| match change {
            Change::AddEdge { id, edge, .. } => {
                let ends = [edge.from.of, edge.to.end().of].map(|of| match of {
                    Owner::Node(node) => node,
                    Owner::Group(_) => unreachable!("there are no groups"),
                });
                Some((*id, ends))
            }
            _ => None,
        });
        edges.collect()
    }

    /// The gains with which edges were added that are not the usual 1.
    fn gains(&self) -> Vec<Value> {
        let changes = self.messages.iter().flat_map(|timed| match &timed.message {
            Message::Edit(changes) => &changes[..],
            _ => &[],
        });
        let gains = changes.filter_map(|change| match change {
            Change::AddEdge { edge, .. } => Some(edge.gain.clone()),
            _ => None,
        });
        gains.filter(|gain| *gain != Ratio(1.0).into()).collect()
    }

    /// The nodes that get the start of this note, and those that are told of its end.
    fn heard_by(&self, number: u32) -> (Vec<NodeId>, Vec<(NodeId, Amount)>) {
        let (mut starts, mut ends) = (Vec::new(), Vec::new());
        for message in &self.messages {
            match message.message {
                Message::Note(node, NoteAction::Start { id, .. }) if id.0 == u64::from(number) => {
                    starts.push(node);
                }
                Message::Note(node, NoteAction::End { id, velocity })
                    if id.0 == u64::from(number) =>
                {
                    ends.push((node, velocity));
                }
                _ => {}
            }
        }
        (starts, ends)
    }

    /// The edges that fade out.
    fn fades(&self) -> Vec<EdgeId> {
        let fades = self
            .messages
            .iter()
            .filter_map(|timed| match &timed.message {
                Message::GainCurve(edge, curve) => {
                    let end = curve.points().last()?;
                    (end.value <= 0.0).then_some(*edge)
                }
                _ => None,
            });
        fades.collect()
    }

    /// The nodes that were told of a chord since there were this many messages.
    fn told_of_chord(&self, since: usize) -> Vec<NodeId> {
        let told = self.messages[since..].iter();
        let told = told.filter_map(|timed| match timed.message {
            Message::Note(node, NoteAction::Chord { .. }) => Some(node),
            _ => None,
        });
        told.collect()
    }
}

/// Instruments of the element, of which none can turn into another.
const LEADS: Element = Element::Leads;

fn sudden(element: Element, instrument: InstrumentId) -> Event {
    Event::Instrument {
        element,
        instrument,
        gradual: false,
    }
}

fn note(element: Element, id: u32) -> Event {
    Event::NoteOn(Note {
        id: NoteId(id),
        element,
        pitch: harmony::Pitch(57),
        velocity: Velocity(80),
    })
}

fn release(element: Element, id: u32) -> Event {
    Event::NoteOff {
        element,
        id: NoteId(id),
    }
}

fn some(element: Element) -> [InstrumentId; 3] {
    let every: Vec<_> = InstrumentSet::all_for(element).iter().take(3).collect();
    every.try_into().expect("a choice of three")
}

#[test]
fn outgoing_instrument_finishes_its_notes_and_leaves() {
    let mut part = Part::new();
    let [a, b, _] = some(LEADS);
    part.block(&[sudden(LEADS, a), note(LEADS, 1)]);
    part.block(&[sudden(LEADS, b), note(LEADS, 2)]);
    let nodes = part.nodes();
    assert_eq!(nodes.len(), 2);
    assert_eq!(part.heard_by(1).0, [nodes[0]]);
    assert_eq!(part.heard_by(2).0, [nodes[1]]);

    // As long as the note is held, it stays.
    part.wait(120);
    assert_eq!(part.nodes(), nodes);
    part.block(&[release(LEADS, 1)]);
    assert_eq!(part.heard_by(1).1, [(nodes[0], Amount::HALF)]);
    part.wait(1);
    assert_eq!(part.nodes(), nodes);
    part.wait(120);
    assert_eq!(part.nodes(), nodes[1..]);
    // The one that plays stays, whatever it does.
    part.block(&[release(LEADS, 2)]);
    part.wait(300);
    assert_eq!(part.nodes(), nodes[1..]);
    assert_eq!(part.fades(), []);
}

#[test]
fn third_instrument_lets_the_first_fade_out() {
    let mut part = Part::new();
    let [a, b, c] = some(LEADS);
    part.block(&[sudden(LEADS, a), note(LEADS, 1)]);
    part.block(&[sudden(LEADS, b), note(LEADS, 2)]);
    part.block(&[sudden(LEADS, c)]);
    let nodes = part.nodes();
    let first = Place::of(LEADS, 0);
    let sends = [BusId::Reverb, BusId::Echo, BusId::PingPongEcho].map(|id| first.send(id));
    assert_eq!(nodes.len(), 3);
    let fading = [first.edge, sends[0], sends[1], sends[2]];
    assert_eq!(part.fades(), fading);

    // A slider that moves meanwhile leaves them alone.
    let told = part.messages.len();
    part.controls.levels[LEADS] = fixed(200);
    part.wait(1);
    let is_disturbed = part.messages[told..]
        .iter()
        .any(|timed| matches!(&timed.message, Message::Gain(edge, _) if fading.contains(edge)));
    assert!(!is_disturbed);
    assert_eq!(part.nodes(), nodes[1..]);
}

#[test]
fn outgoing_instrument_comes_back_with_its_notes() {
    let mut part = Part::new();
    let [a, b, _] = some(LEADS);
    part.block(&[sudden(LEADS, a), note(LEADS, 1)]);
    part.block(&[sudden(LEADS, b)]);
    part.block(&[sudden(LEADS, a), note(LEADS, 2)]);
    let nodes = part.nodes();
    assert_eq!((nodes.len(), part.fades()), (2, vec![]));
    assert_eq!(part.heard_by(2).0, [nodes[0]]);
    // The other one has nothing to play.
    part.wait(60);
    assert_eq!(part.nodes(), nodes[..1]);
}

#[test]
fn instrument_that_fades_out_does_not_come_back() {
    let mut part = Part::new();
    let [a, b, c] = some(LEADS);
    for instrument in [a, b, c, a] {
        part.block(&[sudden(LEADS, instrument)]);
    }
    let nodes = part.nodes();
    assert_eq!(nodes.len(), 4);
    part.block(&[note(LEADS, 1)]);
    assert_eq!(part.heard_by(1).0, nodes[3..]);
}

fn opens(element: Element) -> Event {
    let repeats = Repeats {
        delay: SECOND as u32,
        count: 1,
    };
    Event::LongEcho(LongEcho::Opens { element, repeats })
}

#[test]
fn many_phrases_one_after_the_other_find_room() {
    let mut part = Part::new();
    let [a, ..] = some(LEADS);
    part.block(&[sudden(LEADS, a), note(LEADS, 1)]);
    for id in 2..20 {
        let change = if id % 2 == 0 {
            opens(LEADS)
        } else {
            Event::LongEcho(LongEcho::Ends)
        };
        // Every note is held.
        part.block(&[change, note(LEADS, id)]);
        part.wait(3);
        let track = Place::of(LEADS, id - 1).node;
        assert_eq!(part.heard_by(id).0, [track]);
        let phrase = if id % 2 == 0 { 3 } else { 0 };
        assert_eq!(part.nodes().len(), 3.min(id as usize) + phrase);
    }
}

#[test]
fn phrase_comes_back_as_loud_after_a_seek() {
    let before = 100 * SECOND / BLOCK as u64;
    let mut part = Part::after(before, &[], Rate::CLOCK);
    let time = part.now.time();
    part.block(&[opens(LEADS)]);
    let gains = part.gains();
    let level = echoes::level(Chance::new(1), time);
    assert!(level < 0.9, "{level} would prove little");
    assert_eq!(gains, [Ratio(level.into()).into()], "one for all repeats");
    // Long enough for another level, if it did not follow from the moment at which it opened.
    let event = opens(LEADS);
    let after = 60 * SECOND / BLOCK as u64;
    let again = Part::after(before + after, &[TimedEvent { time, event }], Rate::CLOCK);
    assert_eq!(again.gains(), gains);
}

#[test]
fn phrase_goes_on_with_the_instrument_as_far_as_it_has_turned() {
    let (element, [a, b]) = turning();
    let gradual = Event::Instrument {
        element,
        instrument: b,
        gradual: true,
    };
    let mut part = Part::new();
    part.block(&[sudden(element, a), note(element, 1)]);
    part.block(&[gradual]);
    part.wait(MORPH / SECOND / 4);
    let before = part.messages.len();
    part.block(&[opens(element), note(element, 2)]);
    let messages = &part.messages[before..];
    let track = Place::of(element, 1).node;
    let added = messages.iter().find_map(|timed| match &timed.message {
        Message::Edit(changes) => changes.iter().find_map(|change| match change {
            Change::AddNode { id, node, .. } if *id == track => Some(node),
            _ => None,
        }),
        _ => None,
    });
    let values = &added.expect("the phrase has a track of its own").values;
    let instruments = [FROM, INTO].map(|key| values.get(key).expect("it is set"));
    assert_eq!(instruments, [a, b].map(number_of));
    let Ratio(progress) = values.get(PROGRESS).expect("it is set");
    assert!((progress - 0.25).abs() < 0.001, "{progress}");
    let goes_on = messages.iter().any(|timed| {
        let is_there = |curve: &Curve| curve.points().last().is_some_and(|end| end.value >= 1.0);
        matches!(&timed.message, Message::Curve(Parameter { node, .. }, curve)
            if *node == track && is_there(curve))
    });
    assert!(goes_on);
}

/// A held note goes along, because its node stays and gets the values of the other instrument.
#[test]
fn held_instrument_turns_into_another_one_by_its_values() {
    /// The last value of each parameter of the first track.
    fn values(part: &Part) -> HashMap<(&'static str, u32), Value> {
        let track = Place::of(Element::Pads, 0).node;
        let mut values = HashMap::new();
        for timed in &part.messages {
            if let Message::Value(Parameter { node, name, place }, value) = &timed.message
                && *node == track
            {
                values.insert((*name, *place), value.clone());
            }
        }
        values
    }
    let [a, b] = [InstrumentId::BreathFlutes, InstrumentId::WarmAnalogue];
    let gradual = Event::Instrument {
        element: Element::Pads,
        instrument: b,
        gradual: true,
    };
    let mut turning = Part::new();
    turning.block(&[sudden(Element::Pads, a), note(Element::Pads, 1)]);
    turning.block(&[gradual]);
    turning.wait(MORPH / SECOND + 10);
    let mut other = Part::new();
    other.block(&[sudden(Element::Pads, b), note(Element::Pads, 1)]);
    other.block(&[]);
    other.wait(MORPH / SECOND + 10);
    assert_eq!(turning.nodes().len(), 1);
    let turned = values(&turning);
    assert!(turned.len() > 20, "{turned:?}");
    for (key, expected) in values(&other) {
        if let (Some(Value::Number { number, .. }), Value::Number { number: end, .. }) =
            (turned.get(&key), expected)
        {
            // A dial leaves out steps that nobody hears, and nobody hears what is below -60 dB.
            let [number, end] = [*number, end].map(|number: f64| number.max(-60.0));
            let is_there = (number - end).abs() <= 0.05 + 0.01 * end.abs();
            assert!(is_there, "{key:?}: {number} and not {end}");
        }
    }
}

/// The velocity with which a note starts.
fn velocity(part: &Part, number: u32) -> f64 {
    let velocity = part.messages.iter().find_map(|timed| match timed.message {
        Message::Note(_, NoteAction::Start { id, velocity, .. }) if id.0 == u64::from(number) => {
            Some(velocity.get())
        }
        _ => None,
    });
    velocity.expect("the note starts")
}

#[test]
fn note_that_starts_with_a_turning_instrument_is_as_loud_as_a_later_one() {
    for (element, a, b) in [
        (
            Element::Pads,
            InstrumentId::BreathFlutes,
            InstrumentId::WarmAnalogue,
        ),
        (Element::Bass, InstrumentId::Round, InstrumentId::Sub),
    ] {
        let turns = Event::Instrument {
            element,
            instrument: b,
            gradual: true,
        };
        // Where a performer joins in the middle of the way.
        let middle = MORPH / 2 / BLOCK as u64;
        let events = [
            (0, sudden(element, a)),
            (0, turns),
            (middle, note(element, 1)),
        ];
        let events = events.map(|(block, event)| {
            let time = SampleTime(block * BLOCK as u64);
            TimedEvent { time, event }
        });
        let mut joined = Part::after(middle, &events, Rate::CLOCK);
        joined.block(&[note(element, 2)]);
        // And where the way begins in the block of the note.
        let mut turning = Part::new();
        turning.block(&[sudden(element, a)]);
        turning.wait(1);
        turning.block(&[turns, note(element, 1)]);
        turning.block(&[note(element, 2)]);
        for part in [joined, turning] {
            let [first, second] = [1, 2].map(|id| velocity(&part, id));
            assert!(
                (first - second).abs() < 0.002,
                "{element:?}: {first} {second}"
            );
        }
    }
}

/// The note before gives way as fast as the instrument plays at that moment, halfway from one to the other.
#[test]
fn a_bass_note_gives_way_in_the_time_of_the_turning_instrument() {
    /// The times of release that the node is told.
    fn releases(part: &Part, since: usize) -> Vec<f64> {
        let of = |timed: &TimedMessage| match &timed.message {
            Message::Value(Parameter { name, .. }, Value::Number { number, .. })
                if *name == additive::RELEASE.name() =>
            {
                Some(*number)
            }
            _ => None,
        };
        part.messages[since..].iter().filter_map(of).collect()
    }
    let [a, b] = [InstrumentId::SlowAnalogue, InstrumentId::Sub];
    let turns = Event::Instrument {
        element: Element::Bass,
        instrument: b,
        gradual: true,
    };
    let middle = MORPH / 2 / BLOCK as u64;
    let begun = |events: &[Event]| {
        let time = SampleTime(0);
        let events: Vec<_> = events
            .iter()
            .map(|&event| TimedEvent { time, event })
            .collect();
        let mut part = Part::after(middle, &events, Rate::CLOCK);
        part.block(&[note(Element::Bass, 1)]);
        part.wait(1);
        part
    };
    // While it gives way, and afterwards.
    let times = |mut part: Part, events: &[Event]| {
        let since = part.messages.len();
        part.block(events);
        let short = *releases(&part, since).last().expect("it gives way");
        part.wait(2);
        let usual = *releases(&part, since).last().expect("the usual time");
        assert!(short < usual * 0.5, "{short} {usual}");
        [short, usual]
    };
    let next = note(Element::Bass, 2);
    let first = times(begun(&[sudden(Element::Bass, a)]), &[next]);
    let second = times(begun(&[sudden(Element::Bass, b)]), &[next]);
    let halfway = times(begun(&[sudden(Element::Bass, a), turns]), &[next]);
    // The way can also begin in the block of the note.
    let at_first = times(begun(&[sudden(Element::Bass, a)]), &[turns, next]);
    println!("{first:.3?} {halfway:.3?} {second:.3?}, at first {at_first:.3?}");
    for time in 0..2 {
        let [first, second, halfway, at_first] =
            [first, second, halfway, at_first].map(|times| times[time]);
        assert!(halfway > first * 1.15 && halfway < second / 1.15);
        assert!((at_first / first - 1.0).abs() < 0.05);
    }
}

#[test]
fn outgoing_instrument_hears_of_chords() {
    let mut part = Part::new();
    let [a, b, _] = some(LEADS);
    part.block(&[sudden(LEADS, a), note(LEADS, 1)]);
    part.block(&[sudden(LEADS, b)]);
    let before = part.messages.len();
    part.block(&[Event::Harmony(Music::default().harmony)]);
    assert_eq!(part.told_of_chord(before), part.nodes());
}

/// Two own instruments that can turn into each other, the first of which rings longer after a note that
/// was held for as long as that takes.
fn turning() -> (Element, [InstrumentId; 2]) {
    let pairs = own().flat_map(|a| {
        let others = own().filter(move |&b| a.resembles(b));
        others.map(move |b| (a.definition().element, [a, b]))
    });
    let rings = |id: InstrumentId| id.faded(SampleTime(0), SampleTime(MORPH)).0;
    let longer = pairs.max_by_key(|&(_, [a, b])| rings(a).saturating_sub(rings(b)));
    longer.expect("some can turn into others")
}

#[test]
fn outgoing_instrument_stays_while_it_turns_and_its_notes_ring() {
    let (element, [a, b]) = turning();
    let gradual = Event::Instrument {
        element,
        instrument: b,
        gradual: true,
    };
    let other = InstrumentSet::all_for(element).iter().find(|&id| id != b);
    let leaves = sudden(element, other.expect("there is a choice"));

    // Nothing is held, and all could be over after RINGS.
    let mut part = Part::new();
    part.block(&[sudden(element, a)]);
    part.block(&[gradual]);
    part.block(&[leaves]);
    part.wait(MORPH / SECOND - 1);
    assert_eq!(part.nodes().len(), 2);
    part.wait(2);
    assert_eq!(part.nodes().len(), 1);

    // A note that began before it was the other instrument rings as long as that of the first.
    let mut part = Part::new();
    part.block(&[sudden(element, a), note(element, 1)]);
    part.block(&[gradual]);
    part.block(&[leaves]);
    part.wait(MORPH / SECOND - 1);
    let (start, end) = (SampleTime(0), part.now.time());
    part.block(&[release(element, 1)]);
    let [first, second] = [a, b].map(|id| id.faded(start, end) + RINGS);
    assert!(second < first, "{element:?}");
    while part.nodes().len() > 1 {
        part.block(&[]);
    }
    assert!(part.now.time() >= first, "{element:?}");
}

#[test]
fn nothing_is_sent_to_a_node_that_is_removed() {
    for hertz in [8_000, 11_025, 22_050, 44_100, 48_000] {
        let mut part = Part::at_rate(Rate::new(hertz).expect("a rate in the range"));
        part.block(&[opens(LEADS)]);
        for instrument in some(LEADS) {
            part.block(&[sudden(LEADS, instrument)]);
        }
        part.block(&[note(LEADS, 1)]);
        // At a low rate, the last tick of a block falls on the first sample of the next one.
        for _ in 0..SECOND / BLOCK as u64 {
            part.block_with(
                BLOCK as u64 - 1,
                &[Event::Harmony(Music::default().harmony)],
            );
        }
        part.block(&[Event::LongEcho(LongEcho::Ends)]);
        // The gains of all sends move meanwhile.
        for level in [1000, 200, 700] {
            part.controls.levels[LEADS] = fixed(level);
            part.wait(1);
        }
        let phrase = Phrase::of(0).removed().len();
        assert_eq!(part.nodes().len(), 3);

        let clock = part.arrangement.clock;
        let edges = part.edges();
        let mut removals = 0;
        for removal in &part.messages {
            let Message::Edit(changes) = &removal.message else {
                continue;
            };
            for change in changes {
                let Change::RemoveNode { id } = change else {
                    continue;
                };
                removals += 1;
                for timed in &part.messages {
                    let is_for_it = match &timed.message {
                        Message::Note(node, _)
                        | Message::Value(Parameter { node, .. }, _)
                        | Message::Curve(Parameter { node, .. }, _) => node == id,
                        Message::Gain(edge, _) | Message::GainCurve(edge, _) => edges
                            .iter()
                            .any(|(of, ends)| of == edge && ends.contains(id)),
                        Message::Edit(_) | Message::Transport(_) => false,
                    };
                    let is_before = clock.sample(timed.time) < clock.sample(removal.time);
                    assert!(!is_for_it || is_before, "{hertz} Hz: {timed:?}");
                }
            }
        }
        assert_eq!(removals, 1 + phrase);
    }
}

#[test]
fn notes_of_one_player_give_way_across_instruments() {
    let [a, b, _] = some(Element::Bass);
    let mut part = Part::new();
    part.block(&[sudden(Element::Bass, a), note(Element::Bass, 1)]);
    part.block(&[sudden(Element::Bass, b), note(Element::Bass, 2)]);
    let nodes = part.nodes();
    assert_eq!(part.heard_by(1).1, [(nodes[0], GIVES_WAY)]);

    let [a, b, _] = some(Element::Pads);
    let mut part = Part::new();
    part.block(&[sudden(Element::Pads, a), note(Element::Pads, 1)]);
    part.block(&[sudden(Element::Pads, b), note(Element::Pads, 2)]);
    assert_eq!(part.heard_by(1).1, []);
}

#[test]
fn notes_are_tuned_to_another_echo_once_the_sends_are_there() {
    let mut part = Part::new();
    part.block(&[sudden(LEADS, some(LEADS)[0])]);
    part.block(&[Event::ShortEcho(ShortEcho::PingPong)]);
    let moves = |part: &Part| {
        let is_move = |timed: &&TimedMessage| matches!(timed.message, Message::Value(to, _) if to.name == PING_PONG.name());
        part.messages.iter().filter(is_move).count()
    };
    part.wait(4);
    assert_eq!(moves(&part), 0);
    part.wait(2);
    assert_eq!(moves(&part), 1);

    // Back before anything has moved.
    part.block(&[Event::ShortEcho(ShortEcho::Steady)]);
    part.wait(1);
    part.block(&[Event::ShortEcho(ShortEcho::PingPong)]);
    part.wait(10);
    assert_eq!(moves(&part), 1);
}

#[test]
fn nothing_is_heard_of_a_note_when_its_instrument_leaves() {
    let clock = Clock::new(SampleTime(0), Rate::new(8_000).expect("a rate"));
    for id in own() {
        let element = id.definition().element;
        let end = SampleTime(4 * SECOND);
        let loud = |pitch| Note {
            id: NoteId(1),
            element,
            pitch: harmony::Pitch(pitch),
            velocity: Velocity(127),
        };
        for pitch in [36, 48, 72] {
            let mut direct = Direct::new(id, clock, Chance::new(1));
            let start = Transport::start(Scene::Everyday.controls().tempo);
            let events = [
                (start.time(), Event::NoteOn(loud(pitch))),
                (end, release(element, 1)),
            ];
            let events = events.map(|(time, event)| TimedEvent { time, event });
            let over = id.faded(start.time(), end) + RINGS;
            let blocks = std::iter::successors(Some(start), |now| Some(now.after_block()));
            for now in blocks.take_while(|now| now.time() < over) {
                let is_here = |timed: &&TimedEvent| {
                    (now.time()..now.time() + BLOCK as u64).contains(&timed.time)
                };
                let events: Vec<_> = events.iter().filter(is_here).copied().collect();
                direct.block(now, &events, 1.0);
            }
            assert!(direct.is_silent(), "{id:?} at {pitch}");
        }
    }
}
