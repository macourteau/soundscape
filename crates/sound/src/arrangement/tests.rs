use soundscape_engine::{
    Music,
    audio::Rate,
    chance::Chance,
    event::Velocity,
    instruments::InstrumentSet,
    scenes::{Controls, Scene},
};

use super::*;
use crate::direct::Direct;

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
        let controls = Scene::Everyday.controls();
        let now = Transport::start(controls.tempo);
        let clock = Clock::new(SampleTime(0), rate);
        let chance = Chance::new(1);
        Self {
            arrangement: Arrangement::new(clock, now, chance, &controls, &[]),
            now,
            controls,
            messages: Vec::new(),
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

    /// The nodes that get the start of this note, and those that are told of its end.
    fn heard_by(&self, number: u32) -> (Vec<NodeId>, Vec<(NodeId, Amount)>) {
        let (mut starts, mut ends) = (Vec::new(), Vec::new());
        for message in &self.messages {
            match message.message {
                Message::Note(node, NoteAction::Start { id, .. }) if id.0 == number.into() => {
                    starts.push(node);
                }
                Message::Note(node, NoteAction::End { id, velocity }) if id.0 == number.into() => {
                    ends.push((node, velocity));
                }
                _ => {}
            }
        }
        (starts, ends)
    }

    /// What every fade goes from and to.
    fn fades(&self) -> Vec<(f64, f64)> {
        let fades = self
            .messages
            .iter()
            .filter_map(|timed| match &timed.message {
                Message::GainCurve(_, curve) => {
                    let points = curve.points();
                    Some((points.first()?.value, points.last()?.value))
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
    assert_eq!((nodes.len(), part.fades()), (3, vec![(1.0, 0.0)]));
    part.wait(1);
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

/// Two instruments that can turn into each other, the first of which rings longer after a note that
/// was held for as long as that takes.
fn turning() -> (Element, [InstrumentId; 2]) {
    let pairs = InstrumentId::ALL.iter().flat_map(|&a| {
        let others = InstrumentId::ALL.iter().filter(move |&&b| a.resembles(b));
        others.map(move |&b| (a.definition().element, [a, b]))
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
        for instrument in some(LEADS) {
            part.block(&[sudden(LEADS, instrument)]);
        }
        // At a low rate, the last tick of a block falls on the first sample of the next one.
        for _ in 0..SECOND / BLOCK as u64 {
            part.block_with(
                BLOCK as u64 - 1,
                &[Event::Harmony(Music::default().harmony)],
            );
        }
        assert_eq!(part.nodes().len(), 2);

        let clock = part.arrangement.clock;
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
                        _ => false,
                    };
                    let is_before = clock.sample(timed.time) < clock.sample(removal.time);
                    assert!(!is_for_it || is_before, "{hertz} Hz: {timed:?}");
                }
            }
        }
        assert_eq!(removals, 1);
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
    for id in InstrumentId::ALL {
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
