//! Turns events into sound.
//!
//! Tracks play into the bus of their element and send copies to the shared effects. Every bus leads
//! to another bus or to the master, as `wiring` says, and what the master makes of it is the output.
//! Every track, every bus and the master has an [`EffectChain`].
//!
//! An effect that looks ahead makes its path late. All other paths that meet it are delayed by as
//! much, so that everything stays in step. How late the result is depends only on which effects
//! exist, never on what plays.

mod bus;
mod glue;
mod level;
mod routing;
mod track;
mod wiring;

use serde::{Deserialize, Serialize};

use crate::{
    audio::{BLOCK, Gain, Rate, StereoBlock},
    chance::Chance,
    dsp::Glide,
    echo::{LongEcho, ShortEcho},
    effects::{EffectChain, SlotSettings, total_latency},
    element::{Element, PerElement},
    event::{Event, TimedEvent},
    harmony::Pitch,
    instruments::InstrumentId,
    music::Music,
    scenes::Controls,
    time::SampleTime,
    transport::Transport,
};
use bus::Buses;
pub(crate) use level::wander;
use level::{Smooth, gain, room};
pub use routing::BusId;
use routing::{PerBus, Routing};
use track::Track;
use wiring::WIRING;

/// Seconds in which the sends move to another short echo.
const ECHO_FADE: f32 = 20.0;

/// Seconds in which the others give the lows to the bass when it is switched on, or take them back.
const BASS_CHANGE: f32 = 10.0;

/// Every track, every bus and the master.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mixer {
    music: Music,
    brightness: Smooth,
    tracks: PerElement<Tracks>,
    levels: PerBus<Smooth>,
    /// The short echo that the composer chose last.
    short_echo: ShortEcho,
    /// How much of what tracks send to the ping-pong echo and not to the other one, from 0 to 1.
    ping_pong: Glide,
    /// Goes to [`Music::bass`].
    bass: Glide,
    buses: Buses,
    /// Lowers the mix ahead of the master while many sliders are far up.
    room: Smooth,
    master: EffectChain,
    output_latency: usize,
    #[serde(skip)]
    output: StereoBlock,
}

impl Mixer {
    /// A silent mixer whose first block starts at `start`, with every control already at its value.
    #[must_use]
    pub fn new(chance: Chance, controls: &Controls, start: SampleTime, rate: Rate) -> Self {
        Self::with_routing(chance, controls, start, &WIRING, rate)
    }

    /// The same without the shared effects and the master, which take most of the time. For tests
    /// that listen to elements only.
    #[cfg(test)]
    pub(crate) fn without_shared_effects(
        chance: Chance,
        controls: &Controls,
        start: SampleTime,
    ) -> Self {
        let bus = |id| match id {
            BusId::Element(_) => (WIRING.bus)(id),
            _ => routing::Route {
                effects: &[],
                ..(WIRING.bus)(id)
            },
        };
        let routing = Routing {
            bus,
            glue: None,
            master: &[],
        };
        Self::with_routing(chance, controls, start, &routing, Rate::CLOCK)
    }

    fn with_routing(
        chance: Chance,
        controls: &Controls,
        start: SampleTime,
        routing: &Routing,
        rate: Rate,
    ) -> Self {
        let definitions = InstrumentId::ALL.map(InstrumentId::definition);
        let alone = definitions.iter().flat_map(|definition| definition.effects);
        assert!(
            !alone.chain(routing.master).any(SlotSettings::is_listening),
            "only the effects of a bus can listen to others"
        );
        let buses =
            Buses::new(routing, Track::latency(rate), rate).expect("the wiring has no loop");
        let bass = Glide::at(has_bass(controls));
        Self {
            music: Music {
                rate,
                chance,
                bass: bass.value(),
                ..Music::default()
            },
            bass,
            brightness: Smooth::new(controls.brightness.fraction()),
            tracks: PerElement::default(),
            levels: PerBus::from_fn(|id| Smooth::new(level_of(id, controls, chance, start))),
            short_echo: ShortEcho::default(),
            ping_pong: Glide::default(),
            output_latency: buses.latency() + total_latency(routing.master, rate),
            buses,
            room: Smooth::new(room(&controls.levels)),
            master: EffectChain::new(routing.master, rate),
            output: StereoBlock::SILENCE,
        }
    }

    /// Brings a new mixer to where the music is, ahead of the block that starts now. `events` lead
    /// there, as from [`Playing::events`](crate::Playing::events).
    pub(crate) fn join(&mut self, now: Transport, events: &[TimedEvent], controls: &Controls) {
        self.music.transport = now;
        for timed in events {
            self.apply(*timed, controls.brightness.fraction());
            // Nothing sounds that would have to fade, and notes are tuned to the echo in use.
            self.ping_pong = Glide::at(ping_pong(self.short_echo));
            self.music.short_echo = self.short_echo;
        }
    }

    /// Renders the block that starts now. `events` are those of this block, in the order they
    /// apply.
    pub fn render(&mut self, now: Transport, events: &[TimedEvent], controls: &Controls) {
        let brightness = self.brightness.towards(controls.brightness.fraction()).to;
        self.render_tracks(now, events, brightness);

        self.music.transport = now;
        self.music.bass = self.bass.towards(has_bass(controls), BASS_CHANGE, BLOCK);
        let end = now.after_block().time();
        let levels = PerBus::from_fn(|id| {
            self.levels[id].towards(level_of(id, controls, self.music.chance, end))
        });
        let sends = self.fade_echoes();
        self.buses.start_block(self.music.rate.block(now.time()));
        for (element, tracks) in self.tracks.iter_mut() {
            let bus = BusId::Element(element);
            for track in &mut tracks.list {
                let fade = track.finish_block(&self.music);
                self.buses.add_track(bus, &track.out, fade);
                // The level of the element also applies to what its tracks send.
                for (to, amount) in track.sends() {
                    let gain = levels[bus].times(fade).times(sends[to]).times(amount);
                    self.buses.add_track(to, &track.out, gain);
                }
            }
        }
        self.buses.process(&self.music, &levels);

        // Blocks differ in length at most rates.
        self.output.silence(self.buses.mix.left.len());
        let room = self.room.towards(room(&controls.levels));
        self.output.add(&self.buses.mix, room);
        self.master.process(&self.music, &mut self.output);
    }

    /// Moves the sends of the tracks to the short echo that was chosen last. Returns how open they
    /// are for each bus.
    ///
    /// Notes are tuned to the echo that gets more of them. Out of step with the stronger one, they
    /// would lose their tone when it repeats them.
    fn fade_echoes(&mut self) -> PerBus<Gain> {
        let from = self.ping_pong.value();
        let target = ping_pong(self.short_echo);
        let to = self.ping_pong.towards(target, ECHO_FADE, BLOCK);
        self.music.short_echo = if to < 0.5 {
            ShortEcho::Steady
        } else {
            ShortEcho::PingPong
        };
        PerBus::from_fn(|id| match id {
            BusId::Echo => Gain {
                from: 1.0 - from,
                to: 1.0 - to,
            },
            BusId::PingPongEcho => Gain { from, to },
            _ => Gain::constant(1.0),
        })
    }

    /// Samples per second of the sound.
    pub(crate) const fn rate(&self) -> Rate {
        self.music.rate
    }

    /// Takes the glue away, to compare.
    #[cfg(test)]
    pub(crate) fn remove_glue(&mut self) {
        self.buses.remove_glue();
    }

    /// The reduction of the glue at the end of the block, in decibels.
    #[cfg(test)]
    pub(crate) fn glue_reduction(&self) -> f32 {
        self.buses.glue().map_or(0.0, glue::Glue::reduction)
    }

    /// The finished block, after the master's effects.
    #[must_use]
    pub const fn output(&self) -> &StereoBlock {
        &self.output
    }

    /// Samples by which [`output`](Self::output) is late: what it holds belongs to the time
    /// this much earlier than the block rendered.
    #[must_use]
    pub const fn output_latency(&self) -> usize {
        self.output_latency
    }

    /// What reaches the master.
    #[must_use]
    pub const fn mix(&self) -> &StereoBlock {
        &self.buses.mix
    }

    /// Samples by which [`mix`](Self::mix) and every [`stem`](Self::stem) are late.
    #[must_use]
    pub const fn mix_latency(&self) -> usize {
        self.buses.latency()
    }

    /// The buses that lead straight to the master. Their stems add up to [`mix`](Self::mix).
    pub fn stems(&self) -> impl Iterator<Item = BusId> {
        self.buses.leading_to_master()
    }

    /// The output of one bus.
    #[must_use]
    pub fn stem(&self, id: BusId) -> &StereoBlock {
        self.buses.output(id)
    }

    /// Renders every instrument, applying each event exactly on its sample.
    fn render_tracks(&mut self, now: Transport, events: &[TimedEvent], brightness: f32) {
        for (_, tracks) in self.tracks.iter_mut() {
            tracks.start_block(self.music.chance, now.time(), self.music.rate);
        }
        let mut rendered = 0;
        for timed in events {
            let at = (timed.time - now.time()) as usize;
            debug_assert!(at >= rendered && at < BLOCK, "events are out of order");
            self.render_until(at, &mut rendered, now, brightness);
            self.music.transport = now.at(timed.time);
            self.apply(*timed, brightness);
        }
        self.render_until(BLOCK, &mut rendered, now, brightness);
    }

    /// Renders the ticks from `rendered` to `end` of the block that starts now.
    fn render_until(&mut self, end: usize, rendered: &mut usize, now: Transport, brightness: f32) {
        let rate = self.music.rate;
        let start = rate.sample(now.time());
        let place = |tick| (rate.sample(now.time() + tick as u64) - start) as usize;
        let part = place(*rendered)..place(end);
        // Events at different times can fall on the same sample. The ticks between them count with
        // those that follow, so that every stretch has something to hear.
        if part.is_empty() {
            return;
        }
        let ticks = end - *rendered;
        self.music.transport = now.at(now.time() + *rendered as u64);
        for (_, tracks) in self.tracks.iter_mut() {
            for track in &mut tracks.list {
                track.render(part.clone(), ticks, brightness, &self.music);
            }
        }
        *rendered = end;
    }

    fn apply(&mut self, timed: TimedEvent, brightness: f32) {
        match timed.event {
            // The transport already has the tempo.
            Event::Tempo(_) => {}
            Event::Harmony(plan) => self.music.harmony = plan,
            Event::Instrument {
                element,
                instrument,
                gradual,
            } => {
                let tracks = &mut self.tracks[element];
                match tracks.list.last_mut() {
                    Some(track) if gradual => {
                        track.morph_into(instrument, timed.time);
                        track.tune(self.music.chance, self.music.transport.time());
                    }
                    _ => tracks.start(instrument, self.music.chance, &self.music),
                }
            }
            Event::NoteOn(note) => {
                let tracks = &mut self.tracks[note.element];
                let is_one_player = note.element.is_one_player();
                if is_one_player {
                    tracks.give_way(note.pitch);
                }
                if let Some(track) = tracks.for_note(self.music.rate) {
                    track.note_on(note, brightness, &self.music);
                    if is_one_player {
                        track.accent();
                    }
                }
            }
            Event::NoteOff { element, id } => {
                for track in &mut self.tracks[element].list {
                    track.note_off(id);
                }
            }
            Event::ShortEcho(echo) => self.short_echo = echo,
            Event::LongEcho(change) => {
                for (_, tracks) in self.tracks.iter_mut() {
                    tracks.in_long_echo = false;
                }
                match change {
                    LongEcho::Opens { element, repeats } => {
                        self.music.long_echo = Some((timed.time, repeats));
                        self.tracks[element].in_long_echo = true;
                    }
                    LongEcho::Closes => {}
                    LongEcho::Ends => {
                        self.music.long_echo = None;
                        // What still rings must not get into the next phrase.
                        let tracks = self.tracks.iter_mut();
                        let tracks = tracks.flat_map(|(_, tracks)| &mut tracks.list);
                        tracks.for_each(|track| track.feeds_long_echo = false);
                    }
                }
            }
        }
    }
}

/// How much of what tracks send goes to the ping-pong echo once this one is in use.
const fn ping_pong(echo: ShortEcho) -> f32 {
    match echo {
        ShortEcho::Steady => 0.0,
        ShortEcho::PingPong => 1.0,
    }
}

/// 1 if the bass is switched on, or 0. As for the composer, it does not matter how loud it is.
fn has_bass(controls: &Controls) -> f32 {
    f32::from(u8::from(controls.levels[Element::Bass].is_on()))
}

/// Gain of a bus at one moment.
fn level_of(id: BusId, controls: &Controls, chance: Chance, time: SampleTime) -> f32 {
    match id {
        BusId::Element(element) => gain(wander(controls.levels[element], element, chance, time)),
        BusId::Reverb => controls.reverb.fraction(),
        BusId::Echo | BusId::PingPongEcho | BusId::LongEcho => {
            echo_return(controls.echo.fraction())
        }
    }
}

/// Gain of the return of an echo. It rises quickly, because other sounds would cover the repeats,
/// and flattens, so that none comes back louder than its note.
fn echo_return(control: f32) -> f32 {
    1.2 * (1.0 - (1.0 - control).powi(3))
}

/// The tracks of one element.
///
/// The last one plays new notes. Those before it are outgoing: they finish their notes and are then
/// removed.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Tracks {
    list: Vec<Track>,
    /// Whether the long echo is to repeat new notes.
    in_long_echo: bool,
    /// The last note that others gave way to.
    last: Option<Pitch>,
}

impl Tracks {
    /// Tracks that have room without allocating memory: one that plays, two that are outgoing and
    /// two that fade out quickly. More need several changes within half a second.
    const ROOM: usize = 5;

    /// Seconds in which a note gives way for each second of the attack of the next one. It is gone
    /// before that has risen, which leaves a short dip between them, as where a finger comes back to
    /// a string.
    const GIVES_WAY: f32 = 0.6;

    /// The same for a note at the pitch of the one before. Both are in step and add up more, so it
    /// takes a quicker fall for a dip. Without one, they would be heard as a single long note.
    const GIVES_WAY_TO_A_REPEAT: f32 = 0.3;

    /// The track for a note that starts now. None before the element has an instrument.
    ///
    /// A phrase for the long echo gets a track of its own, whose send is open, and so does what
    /// follows it. The echo therefore never hears older notes that still ring, and hears those of
    /// the phrase to their end.
    fn for_note(&mut self, rate: Rate) -> Option<&mut Track> {
        let last = self.list.last()?;
        if last.feeds_long_echo != self.in_long_echo {
            let mut next = last.successor(rate);
            next.feeds_long_echo = self.in_long_echo;
            // Two may ring out at the same time, as before and after a phrase.
            let finishing = self.list.iter_mut().filter(|track| !track.is_fading_out());
            finishing.rev().skip(2).for_each(Track::fade_out);
            self.list.push(next);
        }
        self.list.last_mut()
    }

    /// Lets all that sounds give way to a note at this pitch that starts now.
    fn give_way(&mut self, pitch: Pitch) {
        let Some(attack) = self.list.last().map(|track| track.profile().attack) else {
            return;
        };
        let is_repeated = self.last.replace(pitch) == Some(pitch);
        let share = if is_repeated {
            Self::GIVES_WAY_TO_A_REPEAT
        } else {
            Self::GIVES_WAY
        };
        self.list
            .iter_mut()
            .for_each(|track| track.give_way(share * attack));
    }

    /// Gives later notes to this instrument. The previous track becomes the outgoing one, and a
    /// track that was still outgoing has to make room for it. If that one has this instrument, it
    /// comes back instead, with the notes it still plays.
    fn start(&mut self, instrument: InstrumentId, chance: Chance, music: &Music) {
        if let Some((_, outgoing)) = self.list.split_last_mut() {
            let returning = |track: &Track| track.id == instrument && !track.is_fading_out();
            if let Some(index) = outgoing.iter().position(returning) {
                self.list[index..].rotate_left(1);
                return;
            }
            outgoing.iter_mut().for_each(Track::fade_out);
        }
        self.list.push(Track::new(instrument, chance, music));
    }

    /// Removes outgoing tracks that are over, empties the others for a new block and makes room for
    /// new ones, which only the first block of an engine has to do.
    fn start_block(&mut self, chance: Chance, now: SampleTime, rate: Rate) {
        let mut remaining = self.list.len();
        self.list.retain(|track| {
            remaining -= 1;
            remaining == 0 || !track.is_over()
        });
        for track in &mut self.list {
            track.out.silence(rate.block(now));
            track.tune(chance, now);
        }
        self.list
            .reserve(Self::ROOM.saturating_sub(self.list.len()));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        routing::{Destination, Route},
        *,
    };
    use crate::{
        audio::SAMPLE_RATE,
        composition::Composition,
        echo::Repeats,
        effects::{
            BandSettings, BandShape, CompressorSettings, EchoSettings, EffectSettings,
            EqualizerSettings, LimiterSettings, Movement, NoteValue, ReverbSettings, Yielding,
        },
        event::{Note, NoteId, Velocity},
        instruments::{InstrumentSet, piano_partials},
        playing::Playing,
        scenes::{Amount, Change, ControlChange, LevelRange, Scene},
        test_sound::{
            Recording, each, level_at, noise, peak, run_chain, scaled, sine, spectrum,
            steepest_step,
        },
        time::seconds,
    };

    const DRONE: BusId = BusId::Element(Element::Drone);

    struct Desk {
        mixer: Mixer,
        controls: Controls,
        now: Transport,
    }

    impl Desk {
        /// A mixer whose drone starts at this level.
        fn new(level: u16) -> Self {
            Self::at_rate(level, Rate::CLOCK)
        }

        fn at_rate(level: u16, rate: Rate) -> Self {
            let mut controls = Scene::Everyday.controls();
            controls.apply(drone_level(level)).expect("a valid level");
            Self {
                mixer: Mixer::new(Chance::new(1), &controls, SampleTime(0), rate),
                now: Transport::start(controls.tempo),
                controls,
            }
        }

        /// Renders one block with events at these offsets.
        fn block(&mut self, events: &[(u64, Event)]) {
            let timed = |&(offset, event): &(u64, Event)| TimedEvent {
                time: self.now.time() + offset,
                event,
            };
            let events: Vec<_> = events.iter().map(timed).collect();
            self.mixer.render(self.now, &events, &self.controls);
            self.now = self.now.after_block();
        }

        /// Renders this many seconds and returns the peak of one stem.
        fn listen(&mut self, seconds: usize, stem: BusId) -> f32 {
            (0..seconds * 375).fold(0.0, |peak, _| {
                self.block(&[]);
                peak.max(self.mixer.stem(stem).peak())
            })
        }
    }

    fn drone_level(level: u16) -> ControlChange {
        let level = Amount::try_from(level).expect("a valid amount");
        ControlChange::Level {
            element: Element::Drone,
            range: LevelRange::new(level, level).expect("a valid range"),
        }
    }

    const INSTRUMENT: Event = Event::Instrument {
        element: Element::Drone,
        instrument: InstrumentId::WarmAnalogue,
        gradual: false,
    };

    /// One that holds its notes and sends them to the echoes, which pads do not.
    const ECHOING: Event = instrument(InstrumentId::GlidingSine, false);

    const fn note_on(id: u32) -> Event {
        Event::NoteOn(Note {
            id: NoteId(id),
            element: Element::Drone,
            pitch: Pitch(60),
            velocity: Velocity(127),
        })
    }

    const fn note_off(id: u32) -> Event {
        Event::NoteOff {
            element: Element::Drone,
            id: NoteId(id),
        }
    }

    #[test]
    fn note_starts_on_its_exact_sample() {
        // Its attack is the quickest.
        let instrument = Event::Instrument {
            element: Element::Drone,
            instrument: InstrumentId::Rubber,
            gradual: false,
        };
        for (hertz, first) in [(8_000, 6), (44_100, 34), (48_000, 37), (192_000, 148)] {
            let rate = Rate::new(hertz).expect("a rate in the range");
            let mut desk = Desk::at_rate(1000, rate);
            desk.block(&[(0, instrument), (37, note_on(1))]);
            let mut heard: Vec<f32> = Vec::new();
            for _ in 0..20 {
                heard.extend(&desk.mixer.stem(DRONE).left);
                desk.block(&[]);
            }
            let first = first + desk.mixer.mix_latency();
            assert_eq!(heard.iter().position(|&s| s != 0.0), Some(first));
        }
    }

    #[test]
    fn events_within_a_block_leave_other_sound_alone() {
        for hertz in [Rate::LOWEST, 48_000] {
            assert_left_alone(Rate::new(hertz).expect("a rate in the range"));
        }
    }

    fn assert_left_alone(rate: Rate) {
        let noise = Event::Instrument {
            element: Element::Noise,
            instrument: InstrumentId::Brown,
            gradual: false,
        };
        let note = Event::NoteOn(Note {
            id: NoteId(1),
            element: Element::Noise,
            pitch: Pitch(60),
            velocity: Velocity(100),
        });
        // At the lowest rate, the first two events fall on the same sample.
        let events = [37, 38, 90].map(|tick| (tick, note_off(9)));
        let [whole, divided] = [&[][..], &events].map(|events| {
            let mut desk = Desk::at_rate(1000, rate);
            desk.block(&[(0, noise), (0, note)]);
            let mut heard = Vec::new();
            for _ in 0..1000 {
                desk.block(events);
                heard.extend(&desk.mixer.stem(BusId::Element(Element::Noise)).left);
            }
            heard
        });
        let apart: Vec<_> = whole.iter().zip(&divided).map(|(a, b)| a - b).collect();
        assert!(peak(&whole) > 1e-3);
        assert!(peak(&apart) < 0.01 * peak(&whole), "{}", peak(&apart));
    }

    #[test]
    fn stems_add_up_to_the_mix() {
        let mut desk = Desk::new(800);
        desk.block(&[(0, ECHOING), (0, note_on(1))]);
        desk.listen(3, DRONE);
        assert!(desk.mixer.stem(BusId::Echo).peak() > 0.0);
        assert!(desk.mixer.stem(BusId::Reverb).peak() > 0.0);
        let mut sum = StereoBlock::SILENCE;
        for stem in desk.mixer.stems() {
            sum.add(desk.mixer.stem(stem), Gain::constant(1.0));
        }
        for (sum, mix) in sum.left.iter().zip(&desk.mixer.mix().left) {
            assert!((sum - mix).abs() < 1e-6);
        }
    }

    #[test]
    fn a_hat_that_is_meant_to_echo_opens_the_send_for_itself_only() {
        const HAT: u8 = 42;
        const ECHOING_HAT: u8 = 44;
        // The peak of an echo after the last of two strokes.
        let echo_of = |keys: [u8; 2], echo: ShortEcho, bus: BusId| {
            let mut desk = Desk::new(0);
            let level = Amount::try_from(700).expect("a valid amount");
            let level = LevelRange::new(level, level).expect("a valid range");
            desk.controls.levels[Element::Percussion] = level;
            let instrument = Event::Instrument {
                element: Element::Percussion,
                instrument: InstrumentId::PaperDrums,
                gradual: false,
            };
            desk.block(&[(0, instrument), (0, Event::ShortEcho(echo))]);
            // The sends take a while to move to an echo.
            desk.listen(25, bus);
            let [_, last] = keys.map(|key| {
                desk.block(&[(
                    0,
                    Event::NoteOn(Note {
                        id: NoteId(9),
                        element: Element::Percussion,
                        pitch: Pitch(key),
                        velocity: Velocity(100),
                    }),
                )]);
                // The echo of the first one fades meanwhile.
                desk.listen(8, bus)
            });
            last
        };
        let ping_pong = |keys| echo_of(keys, ShortEcho::PingPong, BusId::PingPongEcho);
        let plain = ping_pong([ECHOING_HAT, HAT]);
        let echoing = ping_pong([HAT, ECHOING_HAT]);
        let steady = echo_of([HAT, ECHOING_HAT], ShortEcho::Steady, BusId::Echo);
        println!("echoes: plain {plain:.5}, echoing {echoing:.5}, steady {steady:.5}");
        assert!(echoing > plain * 5.0);
        assert!(steady > plain * 2.0 && steady < echoing);
    }

    /// Plays one short note into an echo and returns how loud its first repeat is next to it, in
    /// decibels, if the send of the instrument were as far open as its drift can make it.
    fn loudest_first_repeat(id: InstrumentId, echo: BusId, control: u16) -> f32 {
        let definition = id.definition();
        let element = definition.element;
        let mut desk = Desk::new(0);
        desk.controls.echo = Amount::try_from(control).expect("a valid amount");
        let full = Amount::try_from(1000).expect("a valid amount");
        desk.controls.levels[element] = LevelRange::new(full, full).expect("a valid range");
        // A second is one beat here.
        let (short_echo, ping_pong, apart) = match echo {
            BusId::PingPongEcho => (ShortEcho::PingPong, 1.0, 0.75),
            _ => (ShortEcho::Steady, 0.0, 1.0),
        };
        desk.mixer.ping_pong = Glide::at(ping_pong);
        let instrument = Event::Instrument {
            element,
            instrument: id,
            gradual: false,
        };
        desk.block(&[(0, instrument), (0, Event::ShortEcho(short_echo))]);
        // An echo first fades to the distance that suits the tempo.
        desk.listen(2, echo);

        let opens = Event::LongEcho(LongEcho::Opens {
            element,
            repeats: Repeats {
                delay: 48_000,
                count: 1,
            },
        });
        // Of the drums, only this hat opens the send.
        let is_drum = element == Element::Percussion;
        let note = Event::NoteOn(Note {
            id: NoteId(1),
            element,
            pitch: Pitch(if is_drum { 44 } else { 69 }),
            velocity: Velocity(100),
        });
        let ends = Event::NoteOff {
            element,
            id: NoteId(1),
        };
        let mut heard = [(); 2].map(|()| Recording::default());
        let start = [(0, opens), (0, note)];
        let end = [(0, ends)];
        for block in 0..750 {
            desk.block(match block {
                0 => &start,
                100 => &end,
                _ => &[],
            });
            for (heard, bus) in heard.iter_mut().zip([BusId::Element(element), echo]) {
                heard.left.extend(&desk.mixer.stem(bus).left);
                heard.right.extend(&desk.mixer.stem(bus).right);
            }
        }
        let [strike, echoes] = heard;
        let sent = desk.mixer.tracks[element].list[0].profile().echo_send;
        let most = definition.profile.echo_send * definition.drift.echo_send.exp2();
        let repeat = echoes.between(apart, 2.0 * apart).loudness();
        repeat - strike.between(0.0, apart).loudness() + 20.0 * (most / sent).log10()
    }

    #[test]
    fn echoes_are_heard_and_no_first_repeat_is_louder_than_its_note() {
        let usual = Scene::Everyday.controls().echo.thousandths();
        let echoing = InstrumentId::ALL
            .into_iter()
            .filter(|id| id.definition().profile.echo_send > 0.0);
        let echoes = [BusId::Echo, BusId::PingPongEcho, BusId::LongEcho];
        let cases = echoing.flat_map(|id| echoes.map(|echo| (id, echo)));
        each(cases, |(id, echo)| {
            let most = loudest_first_repeat(id, echo, 1000);
            println!("{id:?}, {echo:?}: at most {most:.1} dB");
            assert!(most <= 0.0, "{id:?}, {echo:?}: {most}");
            // Other sounds would cover weaker ones.
            if matches!(id.definition().element, Element::Bells | Element::Leads) {
                let usual = loudest_first_repeat(id, echo, usual);
                println!("{id:?}, {echo:?}: {usual:.1} dB in Everyday");
                // The owner found the grand piano synthetic with an echo as loud as others have.
                let faintest = if id == InstrumentId::GrandPiano {
                    -16.0
                } else {
                    -8.0
                };
                assert!(usual > faintest, "{id:?}, {echo:?}: {usual}");
            }
        });
    }

    /// A short echo in use, an echo that is measured, the beats between its repeats, which of them
    /// are measured, and the least decibels that one may add to its note.
    type RepeatCase = (ShortEcho, BusId, f32, &'static [f32], f64);

    /// A second is one beat here. Tones are in step with the short echo in use. The bars of the long
    /// one can be a third of a cycle off for tones that suit the ping-pong echo. A repeat half as
    /// strong then takes 1.25 dB away, and a little more with what the filters turn.
    const REPEATS: [RepeatCase; 4] = [
        (ShortEcho::Steady, BusId::Echo, 1.0, &[1.0, 2.0, 3.0], 0.0),
        (
            ShortEcho::PingPong,
            BusId::PingPongEcho,
            0.75,
            &[1.0, 2.0, 3.0],
            0.0,
        ),
        (ShortEcho::Steady, BusId::LongEcho, 4.0, &[1.0], 0.0),
        (ShortEcho::PingPong, BusId::LongEcho, 4.0, &[1.0], -1.7),
    ];

    /// Plays one note into an echo. Says for every repeat and every tone how many decibels the
    /// repeat adds to it, on two speakers and on one.
    fn gained_by_repeats(
        id: InstrumentId,
        key: u8,
        (short_echo, echo, beats, repeats, _): RepeatCase,
        tones: impl Fn(&Music) -> Vec<f64>,
    ) -> Vec<(f32, usize, [f64; 2])> {
        let element = id.definition().element;
        let mut desk = Desk::new(0);
        let full = Amount::try_from(1000).expect("a valid amount");
        let full = LevelRange::new(full, full).expect("a valid range");
        desk.controls.levels[element] = full;
        desk.mixer.ping_pong = Glide::at(f32::from(short_echo == ShortEcho::PingPong));
        let instrument = Event::Instrument {
            element,
            instrument: id,
            gradual: false,
        };
        desk.block(&[(0, instrument), (0, Event::ShortEcho(short_echo))]);
        desk.listen(2, DRONE);
        let note = Event::NoteOn(Note {
            id: NoteId(1),
            element,
            pitch: Pitch(key),
            velocity: Velocity(100),
        });
        let opens = Event::LongEcho(LongEcho::Opens {
            element,
            repeats: Repeats {
                delay: 4 * 48_000,
                count: 1,
            },
        });
        let start = [(0, opens), (0, note)];
        let mut heard = [(); 2].map(|()| Recording::default());
        let seconds = beats * (repeats.len() as f32 + 1.0);
        for block in 0..(seconds * 375.0) as usize {
            desk.block(if block == 0 { &start } else { &[] });
            let mut both = desk.mixer.stem(BusId::Element(element)).clone();
            heard[0].push(&both);
            both.add(desk.mixer.stem(echo), Gain::constant(1.0));
            heard[1].push(&both);
        }
        let mut gained = Vec::new();
        for &repeat in repeats {
            for (index, &hertz) in tones(&desk.mixer.music).iter().enumerate() {
                // A lead first has to rise and stay at its pitch.
                let start = beats * repeat + 0.15;
                let levels = [Recording::clone, Recording::mono].map(|side| {
                    heard.each_ref().map(|heard| {
                        let part = side(&heard.between(start, start + 0.5 * beats));
                        level_at(&part.left, hertz)
                    })
                });
                let added = levels.map(|[note, both]| both - note);
                gained.push((repeat, index + 1, added));
            }
        }
        gained
    }

    #[test]
    fn a_melody_never_gets_quieter_when_its_repeat_arrives() {
        for id in InstrumentId::ALL {
            if !matches!(id.definition().element, Element::Bells | Element::Leads) {
                continue;
            }
            for case in REPEATS {
                let (short_echo, echo, .., least) = case;
                for key in [60, 64, 69, 74, 79] {
                    let tones = |music: &Music| vec![music.in_step(music.frequency(Pitch(key)))];
                    for (repeat, _, gained) in gained_by_repeats(id, key, case, tones) {
                        assert!(
                            gained.iter().all(|&gained| gained > least),
                            "{id:?}, {short_echo:?}, {echo:?}, {key}, repeat {repeat}: {gained:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn no_partial_of_a_piano_gets_quieter_when_its_repeat_arrives() {
        // The filters of the echoes turn the highest partials further with every repeat. Nobody hears
        // that a single one of them is this many decibels quieter.
        const UNHEARD: f64 = 0.8;
        let pianos = [InstrumentId::FeltUpright, InstrumentId::GrandPiano];
        let keys = pianos
            .into_iter()
            .flat_map(|id| (60..=79).map(move |key| (id, key)));
        each(keys, |(id, key)| {
            for case in REPEATS {
                let (short_echo, echo, .., least) = case;
                let tones = |music: &Music| {
                    let partials = piano_partials(id, key, music);
                    partials.into_iter().take(5).collect()
                };
                for (repeat, partial, gained) in gained_by_repeats(id, key, case, tones) {
                    assert!(
                        gained.iter().all(|&gained| gained > least - UNHEARD),
                        "{id:?}, {short_echo:?}, {echo:?}, {key}, partial {partial}, repeat {repeat}: {gained:?}"
                    );
                }
            }
        });
    }

    #[test]
    fn level_scales_the_element_and_its_sends() {
        let peaks = [500, 1000].map(|level| {
            let mut desk = Desk::new(level);
            desk.block(&[(0, ECHOING), (0, note_on(1))]);
            desk.listen(2, DRONE);
            [DRONE, BusId::Echo].map(|stem| desk.listen(2, stem))
        });
        for (half, full) in peaks[0].iter().zip(&peaks[1]) {
            assert!((full / half - 4.0).abs() < 0.1, "{peaks:?}");
        }
    }

    #[test]
    fn turning_an_element_down_leaves_only_its_echo() {
        let mut desk = Desk::new(1000);
        desk.block(&[(0, ECHOING), (0, note_on(1))]);
        let full = desk.listen(3, DRONE);
        desk.controls.apply(drone_level(0)).expect("a valid level");
        desk.block(&[]);
        assert!(desk.mixer.stem(DRONE).peak() > full * 0.2, "no sudden cut");
        desk.listen(2, DRONE);
        assert!(desk.listen(1, DRONE) <= 0.0);
        assert!(desk.listen(1, BusId::Echo) > 1e-4);
    }

    #[test]
    fn new_instrument_takes_new_notes_while_the_old_one_finishes() {
        let mut desk = Desk::new(1000);
        desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
        let full = desk.listen(2, DRONE);
        let other = instrument(InstrumentId::BowedMetal, false);
        desk.block(&[(5, other), (5, note_off(1)), (5, note_on(2))]);
        let tracks = |desk: &Desk| desk.mixer.tracks[Element::Drone].list.len();
        assert_eq!(tracks(&desk), 2);
        let fading = desk.mixer.stem(DRONE).peak();
        assert!(fading > full * 0.2, "the old note fades");

        desk.listen(20, DRONE);
        assert_eq!(tracks(&desk), 1);
        assert!(desk.listen(1, DRONE) > full, "the new note goes on");
        desk.block(&[(0, note_off(2))]);
        desk.listen(20, DRONE);
        assert_eq!(
            tracks(&desk),
            1,
            "a silent instrument stays for later notes"
        );
    }

    /// Levels of the bass in decibels, in steps of 50 ms, from the last one before its second note
    /// until a second after it. The first note starts 3 seconds earlier. Either may be left out.
    fn around_a_change(
        instruments: [InstrumentId; 2],
        pitches: [u8; 2],
        velocities: [Option<u8>; 2],
        offset: u64,
    ) -> Vec<f64> {
        let element = Element::Bass;
        let mut desk = Desk::new(1000);
        // It would hide a part of what piles up.
        desk.mixer.remove_glue();
        let mut heard = Vec::new();
        let mut present = None;
        for ((instrument, pitch), velocity) in instruments.into_iter().zip(pitches).zip(velocities)
        {
            let mut events = Vec::new();
            if present.replace(instrument) != Some(instrument) {
                let gradual = false;
                let change = Event::Instrument {
                    element,
                    instrument,
                    gradual,
                };
                events.push((offset, change));
            }
            events.extend(velocity.map(|velocity| {
                let note = Note {
                    id: NoteId(pitch.into()),
                    element,
                    pitch: Pitch(pitch),
                    velocity: Velocity(velocity),
                };
                (offset, Event::NoteOn(note))
            }));
            for block in 0..3 * 375 {
                desk.block(if block == 0 { &events } else { &[] });
                heard.extend_from_slice(&desk.mixer.stem(BusId::Element(element)).left);
            }
        }
        let level = |part: &[f32]| {
            let power = part.iter().map(|s| f64::from(s * s)).sum::<f64>() / part.len() as f64;
            10.0 * power.max(1e-12).log10()
        };
        heard[59 * 2400..81 * 2400]
            .chunks(2400)
            .map(level)
            .collect()
    }

    #[test]
    fn a_bass_note_takes_over_from_the_one_before_without_a_pile_or_a_hole() {
        let basses = InstrumentSet::all_for(Element::Bass);
        let others = basses.iter().filter(|&id| id != InstrumentId::Round);
        let others = others.map(|id| [InstrumentId::Round, id]);
        for instruments in basses.iter().map(|id| [id, id]).chain(others) {
            for [first, second] in [[38, 38], [38, 45], [45, 43]] {
                // Only on one instrument does a repeated note go on in step.
                if first == second && instruments[0] != instruments[1] {
                    continue;
                }
                // Far too soft to be heard, a first note still takes a voice. The second one then
                // plays on the same voice as after a loud one, and each has a pulse width of its own.
                let [both, before, after] = [
                    [Some(100), Some(100)],
                    [Some(100), None],
                    [Some(1), Some(100)],
                ]
                .map(|velocities| around_a_change(instruments, [first, second], velocities, 50));
                let highest = |levels: &[f64]| levels.iter().copied().fold(f64::MIN, f64::max);
                let lowest = both.iter().copied().fold(f64::MAX, f64::min);
                let pile = highest(&both) - highest(&before).max(highest(&after));
                let hole = before[0].min(after[21]) - lowest;
                let what = format!("{instruments:?} {first} {second}: {pile:.1} {hole:.1}");
                println!("{what}");
                assert!(pile < 1.5, "a pile: {what}");
                // While Sub changes slowly by a whole tone, its two notes are opposite for one step.
                assert!(hole < 4.0, "a hole: {what}");
            }
        }
    }

    const fn instrument(instrument: InstrumentId, gradual: bool) -> Event {
        Event::Instrument {
            element: Element::Drone,
            instrument,
            gradual,
        }
    }

    #[test]
    fn gradual_change_stays_on_its_track_and_takes_minutes() {
        use InstrumentId::{SlowOrgan, SoftReed};
        let mut desk = Desk::new(1000);
        desk.block(&[(0, instrument(SlowOrgan, false)), (0, note_on(1))]);
        desk.listen(10, DRONE);
        // What another note would get at that moment.
        let second_partial = |desk: &Desk| {
            let tracks = &desk.mixer.tracks[Element::Drone].list;
            assert_eq!(tracks.len(), 1);
            tracks[0].profile().partials[1].level
        };
        let [from, to] = [SlowOrgan, SoftReed].map(|id| id.definition().profile.partials[1].level);
        assert_eq!(second_partial(&desk), from);
        desk.block(&[(5, instrument(SoftReed, true))]);
        desk.listen(1, DRONE);
        assert!((second_partial(&desk) - from).abs() < 0.001);
        desk.listen(89, DRONE);
        let stored = postcard::to_allocvec(&desk.mixer).expect("a mixer can be stored");
        let mut copy = postcard::from_bytes::<Mixer>(&stored).expect("a readable mixer");
        copy.render(desk.now, &[], &desk.controls);
        desk.mixer.render(desk.now, &[], &desk.controls);
        assert!(copy.output() == desk.mixer.output(), "the morph goes on");
        desk.now = desk.now.after_block();
        assert!((second_partial(&desk) - f32::midpoint(from, to)).abs() < 0.03);
        desk.listen(91, DRONE);
        assert_eq!(second_partial(&desk), to);
        assert!(desk.listen(1, DRONE) > 1e-3, "the held note went along");
    }

    #[test]
    fn a_mixer_that_joins_during_a_gradual_change_goes_on_with_it() {
        use InstrumentId::{SlowOrgan, SoftReed};
        let mut desk = Desk::new(1000);
        let start = [(0, instrument(SlowOrgan, false)), (0, note_on(1))];
        let turn = [(5, instrument(SoftReed, true))];
        let mut playing = Playing::default();
        for events in [&start[..], &turn] {
            for &(offset, event) in events {
                let time = desk.now.time() + offset;
                playing.follow(&TimedEvent { time, event });
            }
            desk.block(events);
            desk.listen(10, DRONE);
        }
        // The change takes three minutes, and 10 seconds of it have passed.
        for (wait, is_there) in [(0, false), (80, false), (85, false), (10, true)] {
            desk.listen(wait, DRONE);
            let mut joined = Desk::new(1000);
            joined.now = desk.now;
            let events = playing.events(desk.now.time());
            joined.mixer.join(desk.now, &events, &desk.controls);
            let profiles = [&mut desk, &mut joined].map(|desk| {
                desk.block(&[]);
                let [track] = &desk.mixer.tracks[Element::Drone].list[..] else {
                    panic!("one track");
                };
                assert_eq!(track.instruments().1.is_none(), is_there);
                *track.profile()
            });
            assert_eq!(profiles[0], profiles[1]);
            assert!(joined.listen(5, DRONE) > 1e-3, "the held note starts again");
        }
    }

    #[test]
    fn a_note_held_since_before_the_join_sounds_like_one_that_starts_there() {
        use InstrumentId::{SlowOrgan, SoftReed};
        // In the middle of a change of instrument.
        let earlier = [
            (100, instrument(SlowOrgan, false)),
            (10, instrument(SoftReed, true)),
            (100, note_on(1)),
        ];
        let earlier = earlier.map(|(second, event)| TimedEvent {
            time: SampleTime(seconds(second)),
            event,
        });
        let [mut held, mut starting] = [&earlier[..], &earlier[..2]].map(|events| {
            let mut desk = Desk::new(1000);
            desk.now = desk.now.at(SampleTime(seconds(100)));
            desk.mixer.join(desk.now, events, &desk.controls);
            desk
        });
        held.block(&[]);
        starting.block(&[(0, note_on(1))]);
        for second in 0..10 {
            for _ in 0..375 {
                assert_eq!(held.mixer.stem(DRONE), starting.mixer.stem(DRONE));
                held.block(&[]);
                starting.block(&[]);
            }
            assert!(held.mixer.stem(DRONE).peak() > 1e-4, "second {second}");
        }
    }

    /// Music with a mixer that has joined it, without the shared effects.
    #[derive(Clone)]
    struct Joined {
        music: Composition,
        mixer: Mixer,
    }

    impl Joined {
        fn new(music: Composition) -> Self {
            let time = music.time();
            let controls = music.steering().current(time);
            let mut mixer = Mixer::without_shared_effects(music.chance(), &controls, time);
            let events = music.playing().without_short_notes().events(time);
            mixer.join(music.transport(), &events, &controls);
            Self { music, mixer }
        }

        fn play(&mut self, seconds: usize) {
            for _ in 0..seconds * 375 {
                let block = self.music.write();
                self.mixer
                    .render(block.start, block.events, &block.controls);
            }
        }

        fn go_to(&mut self, scene: Scene) {
            let controls = scene.controls();
            let levels = controls.levels.iter();
            let levels = levels.map(|(element, &range)| ControlChange::Level { element, range });
            let instruments = controls
                .instruments
                .iter()
                .map(|(element, &allowed)| ControlChange::Instruments { element, allowed });
            for change in levels.chain(instruments) {
                let change = Change::Glide(change);
                self.music.apply(change).expect("a valid change");
            }
        }

        /// What plays the new notes of every element, and how it came to that.
        fn instruments(&self) -> Vec<impl PartialEq + std::fmt::Debug + use<>> {
            let tracks = self.mixer.tracks.iter();
            tracks
                .map(|(_, tracks)| tracks.list.last().map(Track::instruments))
                .collect()
        }

        /// Fails if a sound that joins here differs in its instruments, or loses held notes.
        fn assert_can_be_joined(&self) {
            let mut other = Self::new(self.music.clone());
            for (element, tracks) in other.mixer.tracks.iter() {
                let is_lost = tracks.list.iter().any(Track::is_fading_out);
                assert!(!is_lost, "notes of {element:?} fade out");
            }
            let mut this = self.clone();
            this.play(1);
            other.play(1);
            assert_eq!(this.instruments(), other.instruments());
        }
    }

    #[test]
    fn a_mixer_that_joins_around_a_cancelled_scene_change_has_the_same_instruments() {
        // Each of these turns into another instrument soon, which the other scene excludes.
        for (element, seed) in [
            (Element::Pads, 3),
            (Element::Drone, 0),
            (Element::TunedNoise, 0),
        ] {
            let mut music = Composition::new(seed, Scene::Everyday.controls());
            let turns = |timed: &TimedEvent| matches!(timed.event, Event::Instrument { element: its, gradual: true, .. } if its == element);
            while !music.write().events.iter().any(turns) {
                assert!(music.time().0 < seconds(2 * 3600), "{element:?} never does");
            }
            music.advance(music.time() + seconds(40), &mut Vec::new());
            let mut original = Joined::new(music);
            original.play(5);
            original.go_to(Scene::Still);
            for away in [5, 8, 20] {
                original.play(away);
                original.assert_can_be_joined();
                let mut joined = Joined::new(original.music.clone());
                let mut original = original.clone();
                for wait in [2, 9] {
                    for sound in [&mut original, &mut joined] {
                        sound.go_to(Scene::Everyday);
                        sound.play(wait);
                    }
                    assert_eq!(original.instruments(), joined.instruments());
                    original.assert_can_be_joined();
                }
            }
        }
    }

    #[test]
    fn a_mixer_that_joins_sends_to_the_short_echo_in_use() {
        let mut desk = Desk::new(1000);
        let events = [Event::ShortEcho(ShortEcho::PingPong), ECHOING, note_on(1)];
        desk.block(&events.map(|event| (0, event)));
        // The sends take a while to get there.
        desk.listen(30, DRONE);
        let mut joined = Desk::new(1000);
        joined.now = desk.now;
        let events = events.map(|event| TimedEvent {
            time: desk.now.time(),
            event,
        });
        joined.mixer.join(desk.now, &events, &desk.controls);
        joined.listen(3, DRONE);
        let [usual, heard] = [&mut desk, &mut joined].map(|desk| {
            let echo = desk.listen(3, BusId::PingPongEcho);
            assert!(desk.listen(1, BusId::Echo) < 0.01 * echo);
            echo
        });
        assert!((0.5..2.0).contains(&(heard / usual)), "{usual} {heard}");
    }

    #[test]
    fn outgoing_instrument_comes_back_with_its_notes() {
        let mut desk = Desk::new(1000);
        let other = instrument(InstrumentId::BowedMetal, false);
        desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
        let full = desk.listen(8, DRONE);
        desk.block(&[(5, other), (5, note_on(2))]);
        desk.listen(8, DRONE);
        desk.block(&[(5, INSTRUMENT), (5, note_off(2))]);
        desk.listen(20, DRONE);
        assert_eq!(desk.mixer.tracks[Element::Drone].list.len(), 1);
        let after = desk.listen(8, DRONE);
        assert!((after / full - 1.0).abs() < 0.5, "{full} {after}");
        desk.block(&[(0, note_off(1))]);
        desk.listen(20, DRONE);
        assert!(desk.listen(1, DRONE) < full * 0.01);
    }

    #[test]
    fn third_instrument_fades_the_oldest_quickly() {
        let mut desk = Desk::new(1000);
        let record = |desk: &mut Desk| {
            let mut heard = Vec::new();
            for _ in 0..375 {
                desk.block(&[]);
                heard.extend(&desk.mixer.stem(DRONE).left);
            }
            heard
        };
        // Three instruments one after the other, each still holding its note.
        for (id, first) in [
            (1, INSTRUMENT),
            (2, instrument(InstrumentId::BowedMetal, false)),
        ] {
            desk.block(&[(5, first), (5, note_on(id))]);
            desk.listen(8, DRONE);
        }
        let mut heard = record(&mut desk);
        let usual = steepest_step(&heard);
        desk.block(&[
            (5, instrument(InstrumentId::SlowOrgan, false)),
            (5, note_on(3)),
        ]);
        heard.extend(&desk.mixer.stem(DRONE).left);
        let tracks = |desk: &Desk| desk.mixer.tracks[Element::Drone].list.len();
        assert_eq!(tracks(&desk), 3);
        heard.extend(record(&mut desk));
        let during = steepest_step(&heard);
        assert_eq!(tracks(&desk), 2);
        assert!(during < usual * 1.2, "{usual} {during}");

        // The second instrument was not cut short.
        desk.block(&[(0, note_off(3))]);
        desk.listen(8, DRONE);
        assert_eq!(tracks(&desk), 2);
        let peak = desk.listen(1, DRONE);
        assert!(peak > 0.05, "{peak}");
    }

    #[test]
    fn a_quick_fade_continues_exactly_from_a_snapshot() {
        let mut desk = Desk::new(1000);
        for id in 1..=3 {
            desk.block(&[(0, INSTRUMENT), (0, note_on(id))]);
            desk.listen(1, DRONE);
        }
        desk.block(&[(0, INSTRUMENT)]);
        for _ in 0..90 {
            desk.block(&[]);
        }
        let bytes = postcard::to_allocvec(&desk.mixer).expect("a mixer can be written");
        let mut copy = Desk {
            mixer: postcard::from_bytes(&bytes).expect("a valid copy"),
            ..desk
        };
        for _ in 0..375 {
            desk.block(&[]);
            copy.block(&[]);
            assert_eq!(desk.mixer.output(), copy.mixer.output());
        }
    }

    /// A drone played through this routing: the mix and the output from the moment its sound
    /// arrives, and the difference between the mix and the sum of the stems.
    fn aligned(routing: &Routing) -> [Vec<f32>; 3] {
        const HEARD: usize = 400 * BLOCK;
        let mut desk = Desk::new(1000);
        let chance = Chance::new(1);
        desk.mixer =
            Mixer::with_routing(chance, &desk.controls, SampleTime(0), routing, Rate::CLOCK);
        // An echo first fades to the distance that suits the tempo.
        desk.listen(2, DRONE);
        desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
        let [mut mix, mut output, mut missing] = [(); 3].map(|()| Vec::new());
        while output.len() < HEARD + desk.mixer.output_latency() {
            mix.extend(&desk.mixer.mix().left);
            output.extend(&desk.mixer.output().left);
            let mut sum = StereoBlock::SILENCE;
            for id in desk.mixer.stems() {
                sum.add(desk.mixer.stem(id), Gain::constant(-1.0));
            }
            sum.add(desk.mixer.mix(), Gain::constant(1.0));
            missing.extend(sum.left);
            desk.block(&[]);
        }
        let mix = mix.split_off(desk.mixer.mix_latency());
        let output = output.split_off(desk.mixer.output_latency());
        [mix, output, missing].map(|mut heard| {
            heard.truncate(HEARD);
            heard
        })
    }

    /// Far below its ceiling, a limiter does nothing but look ahead.
    const AHEAD: SlotSettings = SlotSettings::only(EffectSettings::Limiter(LimiterSettings {
        boost: 1.0,
        ceiling: 1_000.0,
        release: 1.0,
    }));

    /// A route to the master.
    const fn to_master(effects: &'static [SlotSettings], sends: &'static [(BusId, f32)]) -> Route {
        Route {
            effects,
            destination: Destination::Master,
            sends,
        }
    }

    const PADS: BusId = BusId::Element(Element::Pads);
    const LEADS: BusId = BusId::Element(Element::Leads);

    #[test]
    fn what_an_effect_listens_to_is_in_step_to_the_sample() {
        /// Takes away what it hears. Only a sound that is the same to the sample leaves nothing.
        const WITHOUT: SlotSettings =
            SlotSettings::only(EffectSettings::Without).listening_to(&[LEADS]);
        const REVERB: SlotSettings = SlotSettings::only(EffectSettings::Reverb(ReverbSettings {
            low_decay: 1.0,
            decay: 1.0,
            high_decay: 0.5,
        }));

        /// The drone feeds the pads and the leads, and the pads listen to the leads.
        const fn wire(
            id: BusId,
            leads: &'static [SlotSettings],
            pads: &'static [SlotSettings],
        ) -> Route {
            match id {
                DRONE => to_master(&[], &[(PADS, 1.0), (LEADS, 1.0)]),
                LEADS => to_master(leads, &[]),
                PADS => to_master(pads, &[]),
                _ => to_master(&[], &[]),
            }
        }
        // The one that listens is early, late or both, and another chain has to run at the rate of
        // the clock.
        let wirings: [fn(BusId) -> Route; 6] = [
            |id| wire(id, &[], &[WITHOUT]),
            |id| wire(id, &[AHEAD], &[WITHOUT]),
            |id| wire(id, &[], &[AHEAD, WITHOUT]),
            |id| wire(id, &[AHEAD, AHEAD], &[AHEAD, WITHOUT, AHEAD]),
            |id| wire(id, &[], &[AHEAD, WITHOUT, REVERB]),
            |id| wire(id, &[AHEAD], &[WITHOUT, REVERB]),
        ];
        for hertz in [Rate::LOWEST, 44_100, 48_000, Rate::HIGHEST] {
            let rate = Rate::new(hertz).expect("a rate in the range");
            for (case, bus) in wirings.into_iter().enumerate() {
                let mut desk = Desk::at_rate(1000, rate);
                let full = Amount::try_from(1000).expect("a valid amount");
                let full = LevelRange::new(full, full).expect("a valid range");
                desk.controls.levels = PerElement::from_fn(|_| full);
                let routing = Routing {
                    bus,
                    glue: None,
                    master: &[],
                };
                let chance = Chance::new(1);
                desk.mixer =
                    Mixer::with_routing(chance, &desk.controls, SampleTime(0), &routing, rate);
                desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
                assert!(desk.listen(2, LEADS) > 0.05);
                let left = desk.listen(1, PADS);
                assert!(left <= 0.0, "case {case} at {hertz} Hz: {left}");
            }
        }
    }

    /// The pads make room for the leads in both ways, and a band of the leads moves.
    const MAKING_ROOM: Routing = Routing {
        glue: None,
        bus: |id| match id {
            LEADS => to_master(&[MOVING], &[]),
            PADS => to_master(&[COMPRESSED, YIELDING], &[]),
            _ => to_master(&[], &[]),
        },
        master: &[],
    };
    const COMPRESSED: SlotSettings =
        SlotSettings::only(EffectSettings::Compressor(CompressorSettings {
            threshold: -40.0,
            ratio: 2.0,
            knee: 6.0,
            attack: 0.02,
            release: 0.25,
            lasting: None,
            most: f32::INFINITY,
            make_up: 0.0,
        }))
        .listening_to(&[LEADS]);
    const YIELDING: SlotSettings = equalizer(&[BandSettings {
        yields: Some(Yielding {
            from: -50.0,
            to: -30.0,
            most: 3.0,
            attack: 0.1,
            release: 1.0,
        }),
        ..BandSettings::new(BandShape::Bell(0.0), 500.0, 0.7)
    }])
    .listening_to(&[LEADS]);
    const MOVING: SlotSettings = equalizer(&[BandSettings {
        movement: Some(Movement {
            path: 1,
            seconds: 10.0,
            octaves: 0.3,
            gain: 1.0,
            q: 0.3,
        }),
        ..BandSettings::new(BandShape::Bell(0.0), 500.0, 0.7)
    }]);

    const fn equalizer(bands: &'static [BandSettings]) -> SlotSettings {
        SlotSettings::only(EffectSettings::Equalizer(EqualizerSettings {
            bands,
            trim: 0.0,
        }))
    }

    /// Pads and a lead with this level, which both hold a note, in a mixer where the pads make room.
    fn pads_beside_a_lead(level: u16, rate: Rate) -> Desk {
        let mut desk = Desk::at_rate(0, rate);
        for (element, level) in [(Element::Pads, 700), (Element::Leads, level)] {
            let level = Amount::try_from(level).expect("a valid amount");
            desk.controls.levels[element] = LevelRange::new(level, level).expect("a valid range");
        }
        let chance = Chance::new(1);
        desk.mixer = Mixer::with_routing(chance, &desk.controls, SampleTime(0), &MAKING_ROOM, rate);
        let notes = [
            (Element::Pads, InstrumentId::WarmAnalogue),
            (Element::Leads, InstrumentId::GlidingSine),
        ];
        for (element, instrument) in notes {
            let start = Event::Instrument {
                element,
                instrument,
                gradual: false,
            };
            let note = Event::NoteOn(Note {
                id: NoteId(element as u32),
                element,
                pitch: Pitch(72),
                velocity: Velocity(100),
            });
            desk.block(&[(0, start), (0, note)]);
        }
        desk
    }

    #[test]
    fn nothing_makes_room_for_a_sound_that_is_turned_down() {
        let [without, muted, heard] = [None, Some(0), Some(700)].map(|level| {
            let mut desk = pads_beside_a_lead(level.unwrap_or(0), Rate::CLOCK);
            if level.is_none() {
                desk.block(&[(
                    0,
                    Event::NoteOff {
                        element: Element::Leads,
                        id: NoteId(Element::Leads as u32),
                    },
                )]);
            } else {
                desk.block(&[]);
            }
            let mut pads = Vec::new();
            for _ in 0..4 * 375 {
                desk.block(&[]);
                pads.extend(&desk.mixer.stem(PADS).left);
            }
            pads
        });
        assert!(peak(&without) > 0.01);
        assert!(without == muted, "a lead that nobody hears");
        assert!(peak(&heard[96_000..]) < 0.7 * peak(&without[96_000..]));
    }

    #[test]
    fn making_room_continues_exactly_from_a_snapshot_without_allocating() {
        for hertz in [Rate::LOWEST, 44_100, 48_000, Rate::HIGHEST] {
            let rate = Rate::new(hertz).expect("a rate in the range");
            let mut desk = pads_beside_a_lead(700, rate);
            desk.listen(2, PADS);
            let bytes = postcard::to_allocvec(&desk.mixer).expect("a mixer can be written");
            let mut copy = Desk {
                mixer: postcard::from_bytes(&bytes).expect("a valid copy"),
                controls: desk.controls,
                now: desk.now,
            };
            for _ in 0..3 * 375 {
                desk.block(&[]);
                copy.block(&[]);
                assert_eq!(desk.mixer.mix(), copy.mixer.mix(), "at {hertz} Hz");
            }
            let (now, controls) = (desk.now, desk.controls);
            let allocations =
                allocation_counter::measure(|| desk.mixer.render(now, &[], &controls));
            assert_eq!(allocations.count_total, 0, "at {hertz} Hz");
        }
    }

    #[test]
    #[should_panic(expected = "only the effects of a bus can listen to others")]
    fn a_master_that_listens_is_refused() {
        let routing = Routing {
            master: &[YIELDING],
            ..MAKING_ROOM
        };
        let controls = Scene::Everyday.controls();
        Mixer::with_routing(
            Chance::new(1),
            &controls,
            SampleTime(0),
            &routing,
            Rate::CLOCK,
        );
    }

    #[test]
    fn effects_that_look_ahead_leave_everything_in_step() {
        const ECHO: SlotSettings = SlotSettings::only(EffectSettings::Echo(EchoSettings {
            interval: NoteValue::Eighth,
            feedback: 0.5,
            lean: 0.0,
        }));

        /// The drone reaches the master directly, through the echo, and through the reverb, which
        /// the echo feeds as well. The pads' bus serves as a group for the echo.
        const fn wire(id: BusId, effects: [&'static [SlotSettings]; 4]) -> Route {
            let [drone, echo, reverb, group] = effects;
            let (effects, destination, sends): (_, _, &[_]) = match id {
                DRONE => (drone, Destination::Master, &[(PADS, 0.5)]),
                BusId::Echo => (echo, Destination::Bus(PADS), &[(BusId::Reverb, 0.3)]),
                BusId::Reverb => (reverb, Destination::Master, &[]),
                PADS => (group, Destination::Master, &[]),
                _ => (&[], Destination::Master, &[]),
            };
            Route {
                effects,
                destination,
                sends,
            }
        }
        let plain = Routing {
            bus: |id| wire(id, [&[], &[ECHO], &[], &[]]),
            glue: None,
            master: &[],
        };
        let expected = aligned(&plain);
        assert!(expected[0].iter().any(|s| s.abs() > 0.01));
        let ahead = [
            Routing {
                bus: |id| wire(id, [&[AHEAD], &[ECHO], &[], &[]]),
                ..plain
            },
            Routing {
                bus: |id| wire(id, [&[], &[AHEAD, ECHO], &[], &[AHEAD]]),
                master: &[AHEAD],
                ..plain
            },
            Routing {
                bus: |id| wire(id, [&[], &[ECHO], &[AHEAD, AHEAD], &[]]),
                ..plain
            },
        ];
        for (case, routing) in ahead.iter().enumerate() {
            let heard = aligned(routing);
            for (what, (heard, expected)) in heard.iter().zip(&expected).enumerate() {
                let differs = |(a, b): (&f32, &f32)| (a - b).abs() > 1e-6;
                let first = heard.iter().zip(expected).position(differs);
                assert_eq!(first, None, "case {case}, signal {what}");
            }
        }
        assert!(expected[2].iter().all(|s| s.abs() < 1e-6));
    }

    fn bell(id: u32, pitch: u8) -> Event {
        Event::NoteOn(Note {
            id: NoteId(id),
            element: Element::Bells,
            pitch: Pitch(pitch),
            velocity: Velocity(110),
        })
    }

    /// Plays bells before, during and after a phrase for the long echo, as far as they are wanted.
    /// Returns the long echo and the bells.
    fn bells_around_a_phrase(repeated: bool, around: bool) -> [Vec<f32>; 2] {
        let opens = Event::LongEcho(LongEcho::Opens {
            element: Element::Bells,
            repeats: Repeats {
                delay: 3 * 48_000,
                count: 2,
            },
        });
        let instrument = Event::Instrument {
            element: Element::Bells,
            instrument: InstrumentId::SmallGlass,
            gradual: false,
        };
        let mut desk = Desk::new(0);
        // It would let each sound move all others.
        desk.mixer.remove_glue();
        let mut heard = [const { Vec::new() }; 2];
        for (events, is_wanted) in [
            (&[(0, instrument), (9, bell(1, 69))][..], [true, around]),
            (&[(5, opens), (5, bell(2, 74))], [repeated, true]),
            (&[(7, bell(3, 76))], [true; 2]),
            (
                &[(0, Event::LongEcho(LongEcho::Closes)), (3, bell(4, 81))],
                [repeated, around],
            ),
            (&[], [true; 2]),
        ] {
            let mut wanted = Vec::new();
            for &(offset, event) in events {
                let is_note = matches!(event, Event::NoteOn(_));
                if is_wanted[usize::from(is_note)] {
                    wanted.push((offset, event));
                }
            }
            for block in 0..750 {
                desk.block(if block == 0 { &wanted } else { &[] });
                heard[0].extend(&desk.mixer.stem(BusId::LongEcho).left);
                heard[1].extend(&desk.mixer.stem(BusId::Element(Element::Bells)).left);
            }
        }
        let tracks = &desk.mixer.tracks[Element::Bells].list;
        assert!(tracks.iter().all(|track| !track.is_fading_out()));
        heard
    }

    #[test]
    fn long_echo_repeats_the_phrase_alone_and_leaves_the_notes_as_they_are() {
        let [all, bells] = bells_around_a_phrase(true, true);
        let [phrase, _] = bells_around_a_phrase(true, false);
        assert!(peak(&phrase) > 1e-3);
        assert!(all == phrase, "notes before and after the phrase");
        let [nothing, unchanged] = bells_around_a_phrase(false, true);
        assert!(peak(&nothing) <= 0.0);
        let apart: Vec<_> = bells.iter().zip(&unchanged).map(|(a, b)| a - b).collect();
        assert!(peak(&bells) > 0.01 && peak(&apart) < 1e-6);
    }

    #[test]
    fn an_ended_echo_hears_nothing_of_the_next_phrase_from_the_old_one() {
        let opens = Event::LongEcho(LongEcho::Opens {
            element: Element::Drone,
            repeats: Repeats {
                delay: 48_000,
                count: 1,
            },
        });
        let mut desk = Desk::new(1000);
        desk.block(&[(0, ECHOING), (0, opens), (0, note_on(1))]);
        assert!(desk.listen(4, BusId::LongEcho) > 1e-3);
        desk.block(&[(0, Event::LongEcho(LongEcho::Ends))]);
        desk.listen(3, DRONE);
        desk.block(&[(0, opens)]);
        // The note goes on, but no new one belongs to the phrase.
        assert!(desk.listen(4, DRONE) > 1e-3);
        assert!(desk.listen(4, BusId::LongEcho) <= 0.0);
    }

    #[test]
    fn many_phrases_one_after_the_other_find_room() {
        let mut desk = Desk::new(1000);
        desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
        for id in 2..20 {
            let change = if id % 2 == 0 {
                LongEcho::Opens {
                    element: Element::Drone,
                    repeats: Repeats {
                        delay: 48_000,
                        count: 1,
                    },
                }
            } else {
                LongEcho::Closes
            };
            desk.block(&[(0, Event::LongEcho(change)), (0, note_on(id))]);
            desk.listen(1, DRONE);
            let tracks = &desk.mixer.tracks[Element::Drone].list;
            assert_eq!(tracks.len(), 3.min(id as usize));
            assert_eq!(tracks.capacity(), Tracks::ROOM);
        }
    }

    #[test]
    fn snapshot_of_the_most_tracks_with_the_largest_instruments_stays_below_the_limit() {
        for hertz in [Rate::LOWEST, 48_000, Rate::HIGHEST] {
            assert_fits(Rate::new(hertz).expect("a rate in the range"));
        }
    }

    fn assert_fits(rate: Rate) {
        /// A snapshot may take 1.5 MB, and what the mixer does not hold needs less than 10 KB.
        const LIMIT: usize = 1_490_000;
        let size = |id: InstrumentId| {
            let instrument = postcard::to_allocvec(&id.build());
            instrument.expect("an instrument can be written").len()
        };
        let mut desk = Desk::at_rate(1000, rate);
        let instruments = Element::ALL.map(|element| {
            let theirs = InstrumentSet::all_for(element).iter();
            let instrument = theirs.max_by_key(|&id| size(id)).expect("an instrument");
            let gradual = false;
            (
                0,
                Event::Instrument {
                    element,
                    instrument,
                    gradual,
                },
            )
        });
        desk.block(&instruments);
        for track in 0..Tracks::ROOM as u32 {
            let mut events = Vec::new();
            for element in Element::ALL {
                // Phrases for the long echo take turns with others, each on a track of its own.
                events.push(Event::LongEcho(if track % 2 == 0 {
                    LongEcho::Closes
                } else {
                    LongEcho::Opens {
                        element,
                        repeats: Repeats {
                            delay: Repeats::REACH,
                            count: 1,
                        },
                    }
                }));
                // As many notes as any of them can play together.
                events.extend((0..12).map(|voice| {
                    Event::NoteOn(Note {
                        id: NoteId(u32::MAX - voice),
                        element,
                        pitch: Pitch(48 + voice as u8 * 3),
                        velocity: Velocity(127),
                    })
                }));
            }
            let events: Vec<_> = events.into_iter().map(|event| (0, event)).collect();
            desk.block(&events);
            // The notes have to be heard, because those of the bass give way to the next ones. They
            // must not be gone either before the last track has begun.
            for _ in 0..10 {
                desk.block(&[]);
            }
        }
        for (element, tracks) in desk.mixer.tracks.iter() {
            assert_eq!(tracks.list.len(), Tracks::ROOM, "{element:?}");
        }
        let bytes = postcard::to_allocvec(&desk.mixer).expect("a mixer can be written");
        println!("largest mixer at {rate:?}: {} bytes", bytes.len());
        assert!(bytes.len() < LIMIT, "{} bytes", bytes.len());
    }

    #[test]
    fn sends_move_slowly_from_one_short_echo_to_the_other() {
        let mut desk = Desk::new(1000);
        desk.block(&[(0, ECHOING), (0, note_on(1))]);
        desk.listen(20, DRONE);
        assert!(desk.listen(1, BusId::Echo) > 1e-3);
        assert!(desk.listen(1, BusId::PingPongEcho) <= 0.0);
        let mut heard = Vec::new();
        let mut levels = Vec::new();
        for second in 0..45 {
            let events = [(0, Event::ShortEcho(ShortEcho::PingPong))];
            desk.block(if second == 1 { &events } else { &[] });
            let mut loudest = [0.0_f32; 2];
            for _ in 0..375 {
                desk.block(&[]);
                let stems = [BusId::Echo, BusId::PingPongEcho].map(|id| desk.mixer.stem(id));
                heard.extend((0..BLOCK).map(|i| stems[0].left[i] + stems[1].left[i]));
                loudest = [0, 1].map(|index| loudest[index].max(stems[index].peak()));
            }
            levels.push(loudest);
        }
        for (sound, level) in heard.chunks(48_000).zip(&levels) {
            assert!(steepest_step(sound) < 0.1 * (level[0] + level[1]));
        }
        let [halfway, end] = [levels[8], levels[44]];
        assert!(halfway.iter().all(|&level| level > 3e-4), "{halfway:?}");
        assert!(end[0] < 1e-4 * end[1] && end[1] > 1e-3, "{end:?}");
    }

    /// The low cut of an element, in hertz, and the lowest tone that the composer and its instruments
    /// make, if it has tones. Both are those without a bass, whose range the drone then takes over.
    const LOWS: [(Element, f64, Option<f64>); 8] = [
        (Element::Noise, 20.0, None),
        (Element::TunedNoise, 55.0, Some(110.0)),
        (Element::Drone, 32.0, Some(65.4)),
        (Element::Pads, 70.0, Some(146.8)),
        (Element::Bass, 20.0, Some(49.0)),
        (Element::Bells, 95.0, Some(196.0)),
        (Element::Leads, 130.0, Some(261.6)),
        (Element::Percussion, 20.0, Some(55.0)),
    ];

    /// A sound behind the effects of an element, once they have settled. The bass is switched off.
    fn behind_effects(element: Element, sound: impl Iterator<Item = StereoBlock>) -> Recording {
        let mut mixer = Desk::new(1000).mixer;
        let music = Music::default();
        let chain = mixer.buses.effects_mut(BusId::Element(element));
        let mut heard = Recording::default();
        for mut block in sound {
            chain.process(&music, &mut block);
            heard.left.extend(block.left);
            heard.right.extend(block.right);
        }
        heard.between(1.0, heard.left.len() as f32 / SAMPLE_RATE as f32)
    }

    #[test]
    fn every_element_has_a_low_cut_below_its_lowest_tone() {
        for (element, cut, lowest) in LOWS {
            let gain = |hertz| {
                let heard = behind_effects(element, sine(hertz, 5.0));
                level_at(&heard.left, hertz)
            };
            assert!((gain(cut) + 3.0).abs() < 0.1, "{element:?}: {}", gain(cut));
            assert!(gain(cut / 4.0) < -23.0, "{element:?}: {}", gain(cut / 4.0));
            if let Some(lowest) = lowest {
                // The bands that move reach down to it with a few tenths of a decibel.
                assert!(gain(lowest) > -0.8, "{element:?}: {}", gain(lowest));
            }
        }
    }

    #[test]
    fn the_drone_leaves_the_lowest_range_to_a_bass() {
        // Its lowest tone without a bass, the lowest beside one, and the one above.
        const TONES: [f64; 3] = [65.4, 130.8, 261.6];
        let mut desk = Desk::new(1000);
        // It would lower the drone while the bass plays.
        desk.mixer.remove_glue();
        let notes = [36, 48, 60].map(|pitch| {
            Event::NoteOn(Note {
                id: NoteId(pitch.into()),
                element: Element::Drone,
                pitch: Pitch(pitch),
                velocity: Velocity(100),
            })
        });
        let organ = instrument(InstrumentId::SlowOrgan, false);
        let mut beside = Desk {
            mixer: desk.mixer.clone(),
            ..desk
        };
        for (desk, bass) in [(&mut desk, 0), (&mut beside, 1)] {
            let level = Amount::try_from(bass).expect("a valid amount");
            let level = LevelRange::new(level, level).expect("a valid range");
            desk.controls.levels[Element::Bass] = level;
            desk.block(&[(0, organ), (0, notes[0]), (0, notes[1]), (0, notes[2])]);
            // The cut takes 10 s to move.
            desk.listen(12, DRONE);
        }
        let mut hear = |desk: &mut Desk| {
            let mut heard = Vec::new();
            for _ in 0..4 * 375 {
                desk.block(&[]);
                heard.extend(&desk.mixer.stem(DRONE).left);
            }
            TONES.map(|hertz| level_at(&heard, hertz))
        };
        let [alone, beside] = [&mut desk, &mut beside].map(&mut hear);
        let taken = [0, 1, 2].map(|tone| alone[tone] - beside[tone]);
        println!("taken from {TONES:?} Hz: {taken:.2?} dB");
        assert!(taken[0] > 15.0, "the lowest tone is gone: {taken:?}");
        assert!(taken[1] > 6.0, "the next gives way: {taken:?}");
        assert!(taken[2] < 2.0, "the one above them stays: {taken:?}");
    }

    #[test]
    fn no_low_cut_clicks_when_the_instrument_or_the_bass_changes() {
        let bare = Routing {
            glue: None,
            bus: |_| to_master(&[], &[]),
            master: &[],
        };
        let wiring = Routing {
            glue: None,
            ..WIRING
        };
        let [cut, without] = [wiring, bare].map(|routing| {
            let mut desk = Desk::new(700);
            let chance = Chance::new(1);
            desk.mixer =
                Mixer::with_routing(chance, &desk.controls, SampleTime(0), &routing, Rate::CLOCK);
            let mut heard = Recording::default();
            let changes = [
                (InstrumentId::HummingString, 500),
                (InstrumentId::SlowOrgan, 0),
                (InstrumentId::RubbedBowl, 500),
            ];
            for (id, (instrument, bass)) in (0..).zip(changes) {
                let bass = Amount::try_from(bass).expect("a valid amount");
                desk.controls.levels[Element::Bass] =
                    LevelRange::new(bass, bass).expect("a valid range");
                let start = Event::Instrument {
                    element: Element::Drone,
                    instrument,
                    gradual: false,
                };
                let events = [(3, start), (3, note_off(id)), (3, note_on(id + 1))];
                for block in 0..8 * 375 {
                    desk.block(if block == 0 { &events } else { &[] });
                    let stem = desk.mixer.stem(DRONE);
                    heard.left.extend(&stem.left);
                    heard.right.extend(&stem.right);
                }
            }
            // Clicks reach far above the tones of a drone, where the cut leaves everything alone.
            let highs = |part: &[f32]| {
                let first = 6_000 * part.len() / SAMPLE_RATE as usize;
                spectrum(part)[first..].iter().sum::<f64>()
            };
            let parts = heard.left.as_chunks::<4096>().0.iter();
            let highest = parts.map(|part| highs(part)).fold(0.0, f64::max);
            10.0 * highest.log10()
        });
        println!("{cut:.1} dB, and {without:.1} dB without a cut");
        assert!(cut < without + 3.0, "{cut} dB instead of {without}");
    }

    #[test]
    fn no_track_rumbles_below_its_low_cut() {
        // The lows of these are meant to be heard.
        let has_lows = |element| {
            matches!(
                element,
                Element::Noise | Element::Bass | Element::Percussion
            )
        };
        let others = LOWS.into_iter().filter(|&(element, ..)| !has_lows(element));
        let cases = others.flat_map(|(element, cut, _)| {
            let instruments = InstrumentSet::all_for(element).iter();
            instruments.map(move |instrument| (element, instrument, cut))
        });
        each(cases, |(element, instrument, cut)| {
            let mut desk = Desk::new(0);
            let full = Amount::try_from(1000).expect("a valid amount");
            desk.controls.levels[element] = LevelRange::new(full, full).expect("a valid range");
            let start = Event::Instrument {
                element,
                instrument,
                gradual: false,
            };
            desk.block(&[(0, start)]);
            let mut heard = Recording::default();
            // The composer leaves the range of the held notes to them.
            let lowest = match element {
                Element::Bells => 67,
                Element::Leads => 60,
                _ => 50,
            };
            for pitch in [0, 7, 12, 17].map(|above| lowest + above) {
                let id = NoteId(pitch.into());
                let note = Event::NoteOn(Note {
                    id,
                    element,
                    pitch: Pitch(pitch),
                    velocity: Velocity(100),
                });
                for event in [note, Event::NoteOff { element, id }] {
                    for block in 0..2 * 375 {
                        let events = [(0, event)];
                        desk.block(if block == 0 { &events } else { &[] });
                        let stem = desk.mixer.stem(BusId::Element(element));
                        heard.left.extend(&stem.left);
                        heard.right.extend(&stem.right);
                    }
                }
            }
            let below = heard.share(1.0, cut);
            println!("{instrument:?}: {below:.1} dB below {cut} Hz");
            // The loudest is the hammer of Felt upright, whose knock is meant to be heard.
            assert!(below < -29.0, "{instrument:?}: {below} dB");
        });
    }

    #[test]
    fn only_drone_and_bass_lose_their_width_in_the_lows() {
        let mut mixer = Desk::new(1000).mixer;
        for element in Element::ALL {
            let left_only = sine(50.0, 1.0).map(|mut block| {
                block.right = StereoBlock::SILENCE.right;
                block
            });
            let heard = run_chain(mixer.buses.effects_mut(BusId::Element(element)), left_only);
            let [left, right] = [&heard.left, &heard.right].map(|side| level_at(side, 50.0));
            let is_mono = (left - right).abs() < 1.0;
            let owns_the_lows = matches!(element, Element::Drone | Element::Bass);
            assert_eq!(is_mono, owns_the_lows, "{element:?}: {left} {right}");
        }
    }

    #[test]
    fn shared_effects_get_no_deep_bass() {
        let mut mixer = Desk::new(1000).mixer;
        for id in [BusId::Reverb, BusId::Echo, BusId::PingPongEcho] {
            let mut level = |frequency| {
                let heard = run_chain(mixer.buses.effects_mut(id), sine(frequency, 12.0));
                level_at(&heard.left[480_000..], frequency)
            };
            assert!(level(50.0) < level(400.0) - 20.0);
        }
    }

    #[test]
    fn an_echo_sounds_in_the_same_room_as_its_note() {
        // How loud the reverb is once that of the note has faded for some seconds.
        let [without, with] = [0, 1000].map(|echo| {
            let mut desk = Desk::new(1000);
            desk.controls.echo = Amount::try_from(echo).expect("a valid amount");
            // It would lower the reverb while the echo sounds.
            desk.mixer.remove_glue();
            desk.block(&[(0, ECHOING), (0, note_on(1))]);
            desk.listen(1, DRONE);
            desk.block(&[(0, note_off(1))]);
            desk.listen(5, DRONE);
            desk.listen(1, BusId::Reverb)
        });
        println!("{without} without an echo, {with} with it");
        assert!(with > 1.2 * without, "{with} {without}");
    }

    #[test]
    fn the_reverb_is_dark() {
        let mut mixer = Desk::new(1000).mixer;
        let reverb = mixer.buses.effects_mut(BusId::Reverb);
        let sound = || noise(0.5, 10.0);
        let bands = [Recording::of(sound()), run_chain(reverb, sound())].map(|heard| {
            let bands = heard.between(5.0, 10.0).levels_in_bands();
            bands.means().collect::<Vec<_>>()
        });
        // What it makes of the third of an octave around 1 kHz and of that around 6 kHz.
        let [middle, high] = [10, 17].map(|band| 10.0 * (bands[1][band] / bands[0][band]).log10());
        println!("{middle:.1} dB at 1 kHz, {high:.1} dB at 6 kHz");
        assert!(high < middle - 6.0, "{high} {middle}");
    }

    #[test]
    fn master_only_doubles_normal_levels_and_catches_overload() {
        let mut master = Desk::new(1000).mixer.master;
        let normal = run_chain(&mut master, scaled(sine(300.0, 1.0), 0.25));
        let level = level_at(&normal.left[4_800..], 300.0);
        assert!((level - 20.0 * 0.5_f64.log10()).abs() < 0.05, "{level}");
        let overload = run_chain(&mut master, noise(5.0, 1.0));
        assert!((0.8..0.9).contains(&overload.peak()));
    }

    #[test]
    fn brightness_adds_harmonics_to_a_sounding_note() {
        let mut desk = Desk::new(1000);
        desk.controls.brightness = Amount::try_from(0).expect("a valid amount");
        desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
        let dark = desk.listen(4, DRONE);
        desk.controls.brightness = Amount::try_from(1000).expect("a valid amount");
        desk.listen(2, DRONE);
        let bright = desk.listen(1, DRONE);
        assert!(bright > dark * 1.1, "{dark} {bright}");
    }
}
