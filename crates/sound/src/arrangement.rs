//! What the core has to be told, and when, so that it plays the music.

#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use soundscape_engine::{
    Transport, WrittenBlock,
    audio::BLOCK,
    chance::Chance,
    echo::{LongEcho, Repeats, ShortEcho},
    element::{Element, PerElement},
    event::{Event, Note, NoteId, TimedEvent},
    harmony::{self, HarmonicPlan, PitchClass},
    instruments::{InstrumentId, MORPH, Turn, short_echoes},
    mixer::{BusId, Smooth},
    scenes::Controls,
    time::SampleTime,
};
use tonemill::{
    Amount, Bars, Chord, Meter, NoteAction, Pitch, Position, Tempo,
    curve::{Curve, Point, Shape},
    edit::Change,
    graph::{EdgeId, NodeId, NodeSpec},
    parameter::{Key, ParameterType, Value},
    unit::Ratio,
};

use crate::{
    clock::{Clock, SECOND},
    echoes::{self, Phrase},
    graph::Place,
    held::Held,
    mixer::Mixer,
    own::{self, BRIGHTNESS, FROM, GIVES_WAY, INTO, PING_PONG, PROGRESS, number_of},
    sends::Sends,
};

/// Ticks in which a track fades out that still sounds when its element gets a third instrument.
const FADE: u64 = SECOND / 2;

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
    /// Where the last block began.
    now: Transport,
    brightness: Smooth,
    /// The value of the last block.
    bright: f32,
    /// The short echo to which notes are tuned.
    echo: ShortEcho,
    phrases: Phrases,
    transport: tonemill::Transport,
    messages: VecDeque<TimedMessage>,
}

/// Those that the long echo repeats.
#[derive(Debug, Default)]
struct Phrases {
    /// Those that are in the graph, and when each has faded out, once it does.
    list: Vec<(Phrase, Option<SampleTime>)>,
    /// How many there have been.
    count: u32,
    /// The one that goes on, and the element that plays it.
    open: Option<(Element, Phrase)>,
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
    /// How far notes have opened the sends to the short echoes.
    opened: [f32; 2],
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
    sends: Sends,
    /// What moves the values of its node, unless it is one of the own instruments.
    values: Option<Held>,
    /// The phrase to which its notes belong.
    phrase: Option<Phrase>,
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
            now,
            brightness: Smooth::new(brightness),
            bright: brightness,
            echo: ShortEcho::default(),
            phrases: Phrases::default(),
            transport,
            messages: VecDeque::new(),
        };
        arrangement.send(now.time(), Message::Transport(transport));
        arrangement.open_sends(events);
        for timed in events {
            // Nothing sounds yet that would have to move there.
            if let Event::ShortEcho(echo) = timed.event {
                arrangement.mixer.begin_with(echo);
                arrangement.echo = echo;
            } else {
                arrangement.follow_event(timed, now.time());
            }
        }
        arrangement
    }

    /// Adds what a block needs. Blocks come one after the other, without gaps.
    pub(crate) fn follow(&mut self, block: &WrittenBlock<'_>) {
        self.now = block.start;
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
        let echo = self.mixer.stronger_echo();
        if echo != self.echo {
            self.echo = echo;
            self.send_value(now, PING_PONG, echo == ShortEcho::PingPong);
        }
        // They are open when a note begins.
        self.open_sends(block.events);
        self.move_sends(now);
        self.move_held(block.start);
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
                for node in self.nodes(Held::hears_harmony) {
                    self.send(now, Message::Note(node, action));
                }
                for element in Element::ALL {
                    self.hold_chord(element, now);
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
            Event::ShortEcho(echo) => self.mixer.choose(echo),
            Event::LongEcho(change) => self.change_long_echo(change, timed.time, now),
            // The transport of the block has it.
            Event::Tempo(_) => {}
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
        track.sends.instrument_changed();
        if let Some(values) = &mut track.values {
            let time = self.now.time();
            let profile = turn(track.turns, into, time).profile(self.mixer.chance(), time);
            let messages = &mut self.messages;
            values.turn(self.now, &profile, self.bright, |message| {
                messages.push_back(TimedMessage { time: now, message });
            });
            return;
        }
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
        let tracks = &mut self.tracks[element];
        if let Some((_, outgoing)) = tracks.list.split_last_mut() {
            let returns =
                |track: &Track| track.instrument == instrument && track.fades_until.is_none();
            if let Some(index) = outgoing.iter().position(returns) {
                tracks.list[index..].rotate_left(1);
                return;
            }
        }
        self.fade_out_before(element, 1, now);
        self.add_track(element, instrument, None, None, now);
    }

    /// Lets a track of its own play the notes from here on, on the same instrument. The long echo so
    /// hears those of a phrase to their end, and nothing of older ones that still ring.
    fn succeed_track(&mut self, element: Element, phrase: Option<Phrase>, now: SampleTime) {
        let Some(last) = self.tracks[element].list.last() else {
            return;
        };
        let (instrument, turns) = (last.instrument, last.turns);
        // Two may ring out at the same time, as before and after a phrase.
        self.fade_out_before(element, 2, now);
        self.add_track(element, instrument, turns, phrase, now);
    }

    /// Fades out every track of an element but the latest ones.
    fn fade_out_before(&mut self, element: Element, latest: usize, now: SampleTime) {
        let until = now + FADE;
        let mut faded = Vec::new();
        let list = self.tracks[element].list.iter_mut().rev();
        let staying = list.filter(|track| track.fades_until.is_none());
        for track in staying.skip(latest) {
            track.fades_until = Some(until);
            faded.push((track.place.edge, 1.0));
            faded.extend(
                track
                    .sends
                    .known()
                    .map(|(_, edge, Ratio(gain))| (edge, gain)),
            );
            track.sends.let_go();
        }
        for (edge, gain) in faded {
            let curve = self.curve(now, gain, until, 0.0);
            self.send(now, Message::GainCurve(edge, curve));
        }
    }

    /// Lets a new track play the notes from here on. `turns` are those of [`Track::turns`].
    fn add_track(
        &mut self,
        element: Element,
        instrument: InstrumentId,
        turns: Option<(InstrumentId, SampleTime)>,
        phrase: Option<Phrase>,
        now: SampleTime,
    ) {
        let turns = turns.filter(|(_, until)| now < *until);
        let tracks = &mut self.tracks[element];
        let place = Place::of(element, tracks.count);
        tracks.count += 1;
        let turn = turn(turns, instrument, now);
        let (values, node) = if Held::plays(instrument) {
            let chance = self.mixer.chance();
            let profile = |time| self::turn(turns, instrument, time).profile(chance, time);
            let (values, node) = Held::new(place.node, instrument, self.now, profile, self.bright);
            (Some(values), node)
        } else {
            let node = NodeSpec::new(own::NAME)
                .with_setting(own::INSTRUMENT, number_of(instrument))
                .with_value(BRIGHTNESS, Ratio(self.bright.into()))
                .with_value(PING_PONG, self.echo == ShortEcho::PingPong)
                .with_value(FROM, number_of(turn.from))
                .with_value(INTO, number_of(turn.into))
                .with_value(PROGRESS, Ratio(turn.progress.into()));
            (None, node)
        };
        let mut track = Track {
            place,
            instrument,
            turns,
            held: Vec::new(),
            last: None,
            rings_until: now + RINGS,
            fades_until: None,
            sends: Sends::new(place, phrase.is_some()),
            values,
            phrase,
        };
        track.follow_sends(&self.mixer, element, tracks.opened, now, |_| {});
        let sends = track.sends.known().map(|(id, _, gain)| (id, gain));
        let added = place.added(node, sends, phrase);
        let (is_own, hears_harmony) = match &track.values {
            Some(values) => (false, values.hears_harmony()),
            None => (true, true),
        };
        tracks.list.push(track);
        self.send(now, Message::Edit(added));
        if let Some((_, until)) = turns.filter(|_| is_own) {
            let curve = self.curve(now, turn.progress.into(), until, 1.0);
            let progress = Parameter::new(place.node, PROGRESS);
            self.send(now, Message::Curve(progress, curve));
        }
        if let Some(plan) = self.harmony.filter(|_| hears_harmony) {
            self.send(now, Message::Note(place.node, harmony(&plan, self.clock)));
        }
    }

    /// Lets the notes among these events say how far the sends to the short echoes are open.
    fn open_sends(&mut self, events: &[TimedEvent]) {
        for timed in events {
            if let Event::NoteOn(note) = timed.event
                && let Some(opened) = short_echoes(&note)
            {
                self.tracks[note.element].opened = opened;
            }
        }
    }

    /// Moves the sends of all tracks to where they are in the block that starts now.
    fn move_sends(&mut self, now: SampleTime) {
        let messages = &mut self.messages;
        for (element, tracks) in self.tracks.iter_mut() {
            for track in &mut tracks.list {
                track.follow_sends(&self.mixer, element, tracks.opened, now, |message| {
                    messages.push_back(TimedMessage { time: now, message });
                });
            }
        }
    }

    /// Moves the values of the held sounds to where they are in the block that starts now.
    fn move_held(&mut self, now: Transport) {
        let chance = self.mixer.chance();
        let messages = &mut self.messages;
        let time = now.time();
        for (_, tracks) in self.tracks.iter_mut() {
            for track in &mut tracks.list {
                let Some(values) = &mut track.values else {
                    continue;
                };
                let profile =
                    |time| turn(track.turns, track.instrument, time).profile(chance, time);
                let is_playing = !track.held.is_empty();
                values.follow(now, profile, self.bright, is_playing, |message| {
                    messages.push_back(TimedMessage { time, message });
                });
            }
        }
    }

    /// Lets tuned noise that is held play the notes of the present chord.
    fn hold_chord(&mut self, element: Element, now: SampleTime) {
        let messages = &mut self.messages;
        for track in &mut self.tracks[element].list {
            let plan = self.harmony.as_ref().filter(|_| !track.held.is_empty());
            if let Some(values) = &mut track.values {
                values.hold(plan.map(|plan| &plan.chord), |message| {
                    messages.push_back(TimedMessage { time: now, message });
                });
            }
        }
    }

    /// The change may be `since` a time before the clock.
    fn change_long_echo(&mut self, change: LongEcho, since: SampleTime, now: SampleTime) {
        self.phrases.open = None;
        match change {
            LongEcho::Opens { element, repeats } => {
                let phrase = Phrase::of(self.phrases.count);
                let level = echoes::level(self.mixer.chance(), since);
                self.phrases.count += 1;
                self.phrases.list.push((phrase, None));
                self.phrases.open = Some((element, phrase));
                self.send(now, Message::Edit(phrase.added(repeats, level)));
            }
            LongEcho::Closes => {}
            LongEcho::Ends => {
                let until = now + u64::from(Repeats::FADE);
                let mut faded = Vec::new();
                for (phrase, fades_until) in &mut self.phrases.list {
                    if fades_until.is_none() {
                        *fades_until = Some(until);
                        faded.push(phrase.edge);
                    }
                }
                for edge in faded {
                    let curve = self.curve(now, 1.0, until, 0.0);
                    self.send(now, Message::GainCurve(edge, curve));
                }
            }
        }
    }

    /// Forgets the outgoing tracks and the phrases that are over, and returns what removes their nodes.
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
        let is_over = |(_, until): &(Phrase, Option<SampleTime>)| until.is_some_and(|it| it <= now);
        for (phrase, _) in self.phrases.list.extract_if(.., |phrase| is_over(phrase)) {
            removed.extend(phrase.removed());
            let tracks = self.tracks.iter_mut();
            for track in tracks.flat_map(|(_, tracks)| &mut tracks.list) {
                if track.phrase == Some(phrase) {
                    track.phrase = None;
                    track.sends.forget(BusId::LongEcho);
                }
            }
        }
        removed
    }

    fn start_note(&mut self, note: Note, now: SampleTime) {
        let open = self
            .phrases
            .open
            .filter(|(element, _)| *element == note.element);
        let phrase = open.map(|(_, phrase)| phrase);
        let last = self.tracks[note.element].list.last();
        if last.is_some_and(|track| track.phrase != phrase) {
            self.succeed_track(note.element, phrase, now);
        }
        let Some((track, others)) = self.tracks[note.element].list.split_last_mut() else {
            return;
        };
        let mut messages = Vec::new();
        if note.element.is_one_player() {
            // Within an own node, notes give way by themselves.
            let current = Some(&mut *track).filter(|track| track.values.is_some());
            for track in others.iter_mut().chain(current) {
                let release = track
                    .values
                    .as_mut()
                    .and_then(|values| values.give_way(now));
                messages.extend(release);
                let last = track.last.take();
                messages.extend(last.map(|id| Message::Note(track.place.node, end(id, GIVES_WAY))));
            }
        }
        track.held.push((note.id, now));
        track.last = Some(note.id);
        let action = match &track.values {
            Some(values) => values.plays_notes().then(|| values.start(note)),
            None => Some(start(note)),
        };
        messages.extend(action.map(|action| Message::Note(track.place.node, action)));
        for message in messages {
            self.send(now, message);
        }
        self.hold_chord(note.element, now);
    }

    fn end_note(&mut self, element: Element, id: NoteId, now: SampleTime) {
        for track in &mut self.tracks[element].list {
            let Some(place) = track.held.iter().position(|(held, _)| *held == id) else {
                continue;
            };
            let (_, start) = track.held.swap_remove(place);
            track.release(start, now);
            let plays_it = track.values.as_ref().is_none_or(Held::plays_notes);
            let node = track.place.node;
            if plays_it {
                self.send(now, Message::Note(node, end(id, Amount::HALF)));
            }
            self.hold_chord(element, now);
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

    /// Sends a value to all own instruments.
    fn send_value<T: ParameterType>(&mut self, now: SampleTime, key: Key<T>, value: T) {
        for node in self.nodes(|_| false) {
            self.send(now, Message::Value(Parameter::new(node, key), value.into()));
        }
    }

    fn send(&mut self, time: SampleTime, message: Message) {
        self.messages.push_back(TimedMessage { time, message });
    }

    /// The nodes of all own instruments, and of those held sounds that this picks.
    fn nodes(&self, picks: impl Fn(&Held) -> bool) -> Vec<NodeId> {
        let tracks = self.tracks.iter().flat_map(|(_, tracks)| &tracks.list);
        let tracks = tracks.filter(|track| track.values.as_ref().is_none_or(&picks));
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
    /// Moves its sends to where they are in the block that starts now.
    fn follow_sends(
        &mut self,
        mixer: &Mixer,
        element: Element,
        opened: [f32; 2],
        now: SampleTime,
        send: impl FnMut(Message),
    ) {
        let turn = |time| turn(self.turns, self.instrument, time);
        let open = |to| mixer.open(element, to, opened);
        self.sends.follow(mixer.chance(), now, turn, open, send);
    }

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

/// What the instrument of a track is at a moment. `turns` are those of [`Track::turns`].
fn turn(turns: Option<(InstrumentId, SampleTime)>, into: InstrumentId, time: SampleTime) -> Turn {
    match turns {
        Some((from, until)) if time < until => Turn {
            from,
            into,
            progress: 1.0 - ((until - time) as f32 / MORPH as f32).min(1.0),
        },
        _ => Turn::none(into),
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
