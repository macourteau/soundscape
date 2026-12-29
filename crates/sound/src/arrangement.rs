//! What the core has to be told, and when, so that it plays the music.

#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use soundscape_engine::{
    Transport, WrittenBlock,
    audio::BLOCK,
    chance::Chance,
    echo::ShortEcho,
    element::{Element, PerElement},
    event::{Event, Note, NoteId, TimedEvent},
    harmony::{self, HarmonicPlan, PitchClass},
    instruments::{InstrumentId, MORPH},
    mixer::Smooth,
    scenes::Controls,
    time::SampleTime,
};
use tonemill::{
    Amount, Bars, Chord, Meter, NoteAction, Pitch, Position, Tempo,
    curve::{Curve, Point, Shape},
    edit::Change,
    graph::{EdgeId, NodeId},
    parameter::{Key, ParameterType, Value},
    unit::Ratio,
};

use crate::{
    clock::{Clock, SECOND},
    graph::Place,
    mixer::Mixer,
    own::{BRIGHTNESS, FROM, GIVES_WAY, INTO, PING_PONG, PROGRESS, number_of},
};

/// Ticks in which a track fades out that still sounds when its element gets a third instrument.
const FADE: u64 = SECOND / 2;

/// Ticks from another short echo being chosen until most sends have moved there, from which on
/// notes are tuned to it.
const ECHO_MOVES: u64 = 5 * SECOND;

/// Ticks for which a note is still heard once it counts as [faded](InstrumentId::faded).
const RINGS: u64 = 45 * SECOND;

/// Something to tell the core.
#[derive(Debug)]
pub(crate) enum Message {
    Edit(Vec<Change>),
    Note(NodeId, NoteAction),
    Value(Parameter, Value),
    Curve(Parameter, Curve),
    Gain(EdgeId, Ratio),
    GainCurve(EdgeId, Curve),
    Transport(tonemill::Transport),
}

/// A parameter of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Parameter {
    pub(crate) node: NodeId,
    pub(crate) name: &'static str,
    /// Which one, if it repeats.
    pub(crate) place: u32,
}

impl Parameter {
    pub(crate) const fn new<T>(node: NodeId, key: Key<T>) -> Self {
        Self {
            node,
            name: key.name(),
            place: key.place(),
        }
    }
}

/// A message and the moment at which it applies.
#[derive(Debug)]
pub(crate) struct TimedMessage {
    pub(crate) time: SampleTime,
    pub(crate) message: Message,
}

/// Turns the music into messages, block by block. It never asks the core, so the same music gives
/// the same ones each time.
#[derive(Debug)]
pub(crate) struct Arrangement {
    clock: Clock,
    mixer: Mixer,
    tracks: PerElement<Tracks>,
    harmony: Option<HarmonicPlan>,
    brightness: Smooth,
    /// The value of the last block.
    bright: f32,
    echo: Echo,
    transport: tonemill::Transport,
    messages: VecDeque<TimedMessage>,
}

/// The short echo to which notes are tuned.
#[derive(Debug, Default)]
struct Echo {
    in_use: ShortEcho,
    /// The other one and when it comes into use, while the sends are on their way there.
    next: Option<(ShortEcho, SampleTime)>,
}

/// The tracks of one element, each of which is a node with an instrument.
///
/// The last one plays new notes. Those before it are outgoing: they finish their notes and are then
/// removed.
#[derive(Debug, Default)]
struct Tracks {
    list: Vec<Track>,
    /// How many there have been.
    count: u32,
}

#[derive(Debug)]
struct Track {
    place: Place,
    instrument: InstrumentId,
    /// What it was before, and when it has turned from that into its instrument.
    turns: Option<(InstrumentId, SampleTime)>,
    /// Notes that are not released, and when they started.
    held: Vec<(NoteId, SampleTime)>,
    last: Option<NoteId>,
    /// When all notes are over that were released.
    rings_until: SampleTime,
    /// When it has faded out, once it does.
    fades_until: Option<SampleTime>,
}

impl Arrangement {
    /// Begins at the start of a block, at the beginning of the clock. `events` are what is
    /// [in force](soundscape_engine::Playing::events) then.
    pub(crate) fn new(
        clock: Clock,
        now: Transport,
        chance: Chance,
        controls: &Controls,
        events: &[TimedEvent],
    ) -> Self {
        let brightness = controls.brightness.fraction();
        let bars = Bars::from(Meter::new(4, 4).expect("a common meter"));
        let position = i64::try_from(now.position()).ok().and_then(|position| {
            Position::from_ticks(
                position,
                u32::try_from(Transport::BEAT).ok()?.try_into().ok()?,
            )
        });
        let start = clock.time(now.time());
        let transport = tonemill::Transport::new(clock.sample_rate(), tempo(now), bars)
            .moved_to(start, position.expect("no session is so long"))
            .started(start);
        let mut arrangement = Self {
            clock,
            mixer: Mixer::new(chance, controls, now.time()),
            tracks: PerElement::from_fn(|_| Tracks::default()),
            harmony: None,
            brightness: Smooth::new(brightness),
            bright: brightness,
            echo: Echo::default(),
            transport,
            messages: VecDeque::new(),
        };
        arrangement.send(now.time(), Message::Transport(transport));
        for timed in events {
            // Nothing sounds yet that would have to move there.
            if let Event::ShortEcho(echo) = timed.event {
                arrangement.echo.in_use = echo;
            } else {
                arrangement.follow_event(timed, now.time());
            }
        }
        arrangement
    }

    /// Adds what a block needs. Blocks come one after the other, without gaps.
    pub(crate) fn follow(&mut self, block: &WrittenBlock<'_>) {
        let now = block.start.time();
        if self.transport.tempo(self.clock.time(now)) != tempo(block.start) {
            let time = self.clock.time(now);
            self.transport = self.transport.with_tempo(time, tempo(block.start));
            self.send(now, Message::Transport(self.transport));
        }
        let removed = self.take_removed(now);
        let messages = &mut self.messages;
        self.mixer.follow(block, |message| {
            messages.push_back(TimedMessage { time: now, message });
        });
        self.move_brightness(now, block.controls.brightness.fraction());
        if let Some((echo, _)) = self.echo.next.take_if(|(_, time)| *time <= now) {
            self.echo.in_use = echo;
            self.send_value(now, PING_PONG, echo == ShortEcho::PingPong);
        }
        for timed in block.events {
            self.follow_event(timed, timed.time);
        }
        if !removed.is_empty() {
            // The last events before this block can share a sample with its start, and the core takes
            // in an edit before the notes of its sample.
            self.send(now + (BLOCK as u64 - 1), Message::Edit(removed));
        }
    }

    /// The next message for a moment whose sample comes before this one.
    pub(crate) fn next_before(&mut self, sample: u64) -> Option<TimedMessage> {
        let clock = self.clock;
        self.messages
            .pop_front_if(|message| clock.sample(message.time) < sample)
    }

    /// `now` is the time of the event, unless that was before the clock began.
    fn follow_event(&mut self, timed: &TimedEvent, now: SampleTime) {
        match timed.event {
            Event::Harmony(plan) => {
                self.harmony = Some(plan);
                let action = harmony(&plan, self.clock);
                for node in self.nodes() {
                    self.send(now, Message::Note(node, action));
                }
            }
            Event::Instrument {
                element,
                instrument,
                gradual,
            } => {
                if gradual && !self.tracks[element].list.is_empty() {
                    self.turn(element, instrument, timed.time, now);
                } else {
                    self.start_track(element, instrument, now);
                }
            }
            Event::NoteOn(note) => self.start_note(note, now),
            Event::NoteOff { element, id } => self.end_note(element, id, now),
            Event::ShortEcho(echo) => {
                let is_other = echo != self.echo.in_use;
                self.echo.next = is_other.then_some((echo, now + ECHO_MOVES));
            }
            // The transport of the block has the tempo. No instrument asks for the long echo.
            Event::Tempo(_) | Event::LongEcho(_) => {}
        }
    }

    /// Lets the instrument of an element turn into another one, which may have begun `since` a time
    /// before the clock.
    fn turn(&mut self, element: Element, into: InstrumentId, since: SampleTime, now: SampleTime) {
        let track = self.tracks[element].list.last_mut();
        let track = track.expect("only an instrument that is there can turn into another one");
        let from = std::mem::replace(&mut track.instrument, into);
        let until = since + MORPH;
        track.turns = Some((from, until));
        let node = track.place.node;
        let progress = (now - since) as f64 / MORPH as f64;
        let curve = self.curve(now, progress, until, 1.0);
        for (key, id) in [(FROM, from), (INTO, into)] {
            let value = number_of(id).into();
            self.send(now, Message::Value(Parameter::new(node, key), value));
        }
        self.send(now, Message::Curve(Parameter::new(node, PROGRESS), curve));
    }

    /// Gives later notes to this instrument. A track that was still outgoing has to make room for the
    /// one that is outgoing from here on. If that one has this instrument, it comes back instead, with
    /// the notes it still plays.
    fn start_track(&mut self, element: Element, instrument: InstrumentId, now: SampleTime) {
        let (bright, echo) = (self.bright, self.echo.in_use);
        let tracks = &mut self.tracks[element];
        let mut faded = Vec::new();
        if let Some((_, outgoing)) = tracks.list.split_last_mut() {
            let returns =
                |track: &Track| track.instrument == instrument && track.fades_until.is_none();
            if let Some(index) = outgoing.iter().position(returns) {
                tracks.list[index..].rotate_left(1);
                return;
            }
            for track in outgoing {
                if track.fades_until.is_none() {
                    track.fades_until = Some(now + FADE);
                    faded.push(track.place.edge);
                }
            }
        }
        let place = Place::of(element, tracks.count);
        tracks.count += 1;
        tracks.list.push(Track {
            place,
            instrument,
            turns: None,
            held: Vec::new(),
            last: None,
            rings_until: now + RINGS,
            fades_until: None,
        });
        for edge in faded {
            let curve = self.curve(now, 1.0, now + FADE, 0.0);
            self.send(now, Message::GainCurve(edge, curve));
        }
        let added = place.added(instrument, |node| {
            node.with_value(BRIGHTNESS, Ratio(bright.into()))
                .with_value(PING_PONG, echo == ShortEcho::PingPong)
        });
        self.send(now, Message::Edit(added.into()));
        if let Some(plan) = self.harmony {
            self.send(now, Message::Note(place.node, harmony(&plan, self.clock)));
        }
    }

    /// Forgets the outgoing tracks that are over, and returns what removes their nodes.
    fn take_removed(&mut self, now: SampleTime) -> Vec<Change> {
        let mut removed = Vec::new();
        for (_, tracks) in self.tracks.iter_mut() {
            let mut remaining = tracks.list.len();
            tracks.list.retain(|track| {
                remaining -= 1;
                let is_over = remaining > 0 && track.is_over(now);
                if is_over {
                    removed.push(track.place.removed());
                }
                !is_over
            });
        }
        removed
    }

    fn start_note(&mut self, note: Note, now: SampleTime) {
        let Some((track, others)) = self.tracks[note.element].list.split_last_mut() else {
            return;
        };
        let player = track.place.node;
        track.held.push((note.id, now));
        track.last = Some(note.id);
        // Within a node, notes give way by themselves.
        let ends: Vec<_> = others
            .iter_mut()
            .filter(|_| note.element.is_one_player())
            .filter_map(|other| Some((other.place.node, other.last.take()?)))
            .collect();
        for (other, id) in ends {
            self.send(now, Message::Note(other, end(id, GIVES_WAY)));
        }
        self.send(now, Message::Note(player, start(note)));
    }

    fn end_note(&mut self, element: Element, id: NoteId, now: SampleTime) {
        for track in &mut self.tracks[element].list {
            let Some(place) = track.held.iter().position(|(held, _)| *held == id) else {
                continue;
            };
            let (_, start) = track.held.swap_remove(place);
            track.release(start, now);
            let node = track.place.node;
            self.send(now, Message::Note(node, end(id, Amount::HALF)));
            return;
        }
    }

    /// Lets the brightness of every instrument follow the control for a block.
    fn move_brightness(&mut self, now: SampleTime, control: f32) {
        let to = self.brightness.towards(control).to;
        if to.to_bits() != self.bright.to_bits() {
            self.bright = to;
            self.send_value(now, BRIGHTNESS, Ratio(to.into()));
        }
    }

    /// Sends a value to all instruments.
    fn send_value<T: ParameterType>(&mut self, now: SampleTime, key: Key<T>, value: T) {
        for node in self.nodes() {
            self.send(now, Message::Value(Parameter::new(node, key), value.into()));
        }
    }

    fn send(&mut self, time: SampleTime, message: Message) {
        self.messages.push_back(TimedMessage { time, message });
    }

    /// The nodes of all tracks.
    fn nodes(&self) -> Vec<NodeId> {
        let tracks = self.tracks.iter().flat_map(|(_, tracks)| &tracks.list);
        tracks.map(|track| track.place.node).collect()
    }

    /// A straight line from one share to another.
    fn curve(&self, start: SampleTime, from: f64, end: SampleTime, to: f64) -> Curve {
        let point = |time, value| Point::new(self.clock.time(time), Ratio(value), Shape::Linear);
        let points = [point(start, from), point(end, to)];
        Curve::new(self.clock.time(start), points).expect("it goes on in time, between two shares")
    }
}

impl Track {
    /// Notes when a note is over that ends here.
    fn release(&mut self, start: SampleTime, end: SampleTime) {
        let mut faded = self.instrument.faded(start, end);
        // One that begins before the track is its instrument may ring like the one before.
        if let Some((before, until)) = self.turns
            && start < until
        {
            faded = faded.max(before.faded(start, end));
        }
        self.rings_until = self.rings_until.max(faded + RINGS);
    }

    /// Whether nothing of it is heard any more. One that still turns into another instrument stays,
    /// so that it goes on with that if it comes back.
    fn is_over(&self, now: SampleTime) -> bool {
        let is_turning = self.turns.is_some_and(|(_, until)| now < until);
        self.fades_until.is_some_and(|until| until <= now)
            || self.held.is_empty() && self.rings_until <= now && !is_turning
    }
}

fn tempo(now: Transport) -> Tempo {
    Tempo::from_milli_bpm(now.tempo().milli_bpm()).expect("the slowest tempo is above 0")
}

/// The chords and when they change.
pub(crate) fn harmony(plan: &HarmonicPlan, clock: Clock) -> NoteAction {
    NoteAction::Chord {
        present: chord(plan.chord),
        next: Some((chord(plan.next), clock.exact(plan.chord_ends))),
    }
}

/// The start of a note.
pub(crate) fn start(note: Note) -> NoteAction {
    NoteAction::Start {
        id: tonemill::NoteId(note.id.0.into()),
        pitch: Pitch::new(note.pitch.0.into()).expect("it is a key of a keyboard"),
        velocity: Amount::clamped(f64::from(note.velocity.0) / 127.0),
    }
}

/// The end of a note, released this fast.
pub(crate) fn end(id: NoteId, velocity: Amount) -> NoteAction {
    NoteAction::End {
        id: tonemill::NoteId(id.0.into()),
        velocity,
    }
}

fn chord(chord: harmony::Chord) -> Chord {
    let class = |class: PitchClass| {
        let above_c = Pitch::new(class.above(PitchClass::C).into());
        above_c.expect("it is below 12").into()
    };
    Chord::new(class(chord.root), chord.tones.iter().map(class)).expect("there are 12 notes")
}
