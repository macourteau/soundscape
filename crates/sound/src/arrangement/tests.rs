use soundscape_engine::{
    audio::{BLOCK, Rate},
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
    /// All messages so far, but not those about chords.
    messages: Vec<TimedMessage>,
}

impl Part {
    fn new() -> Self {
        let controls = Scene::Everyday.controls();
        let now = Transport::start(controls.tempo);
        let clock = Clock::new(SampleTime(0), Rate::CLOCK);
        let brightness = controls.brightness.fraction();
        Self {
            arrangement: Arrangement::new(clock, now, brightness, &[]),
            now,
            controls,
            messages: Vec::new(),
        }
    }

    /// Goes on for a block with these events, and returns the messages of it.
    fn block(&mut self, events: &[Event]) -> &[TimedMessage] {
        let time = self.now.time();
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
        let before = self.messages.len();
        self.messages.extend(std::iter::from_fn(|| {
            self.arrangement.next_before(u64::MAX)
        }));
        &self.messages[before..]
    }

    /// Goes on without events for some seconds.
    fn wait(&mut self, seconds: u64) {
        (0..seconds * SECOND / BLOCK as u64).for_each(|_| _ = self.block(&[]));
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

    fn fades(&self) -> usize {
        let is_fade = |timed: &&TimedMessage| matches!(timed.message, Message::Gain(..));
        self.messages.iter().filter(is_fade).count()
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
    assert_eq!(part.fades(), 0);
}

#[test]
fn third_instrument_lets_the_first_fade_out() {
    let mut part = Part::new();
    let [a, b, c] = some(LEADS);
    part.block(&[sudden(LEADS, a), note(LEADS, 1)]);
    part.block(&[sudden(LEADS, b), note(LEADS, 2)]);
    part.block(&[sudden(LEADS, c)]);
    let nodes = part.nodes();
    assert_eq!((nodes.len(), part.fades()), (3, 1));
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
    assert_eq!((nodes.len(), part.fades()), (2, 0));
    assert_eq!(part.heard_by(2).0, [nodes[0]]);
    // The other one has nothing to play.
    part.wait(60);
    assert_eq!(part.nodes(), nodes[..1]);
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
        let is_move = |timed: &&TimedMessage| matches!(timed.message, Message::Value(_, name, _) if name == PING_PONG.name());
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
