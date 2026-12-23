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
mod level;
mod routing;
mod track;
mod wiring;

use serde::{Deserialize, Serialize};

use crate::{
    audio::{BLOCK, StereoBlock},
    chance::Chance,
    dsp::StereoDelay,
    effects::{EffectChain, total_latency},
    element::PerElement,
    event::{Event, TimedEvent},
    instruments::InstrumentId,
    music::Music,
    scenes::Controls,
    time::SampleTime,
    transport::Transport,
};
use bus::Buses;
pub(crate) use level::wander;
use level::{Smooth, gain};
pub use routing::BusId;
use routing::{PerBus, Routing};
use track::Track;
use wiring::WIRING;

/// Every track, every bus and the master.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mixer {
    chance: Chance,
    music: Music,
    brightness: Smooth,
    tracks: PerElement<Tracks>,
    levels: PerBus<Smooth>,
    buses: Buses,
    master: EffectChain,
    /// Makes the output late by whole blocks.
    align: StereoDelay,
    output_latency: usize,
    #[serde(skip)]
    output: StereoBlock,
}

impl Mixer {
    /// A silent mixer whose first block starts at `start`, with every control already at its value.
    #[must_use]
    pub fn new(chance: Chance, controls: &Controls, start: SampleTime) -> Self {
        Self::with_routing(chance, controls, start, &WIRING)
    }

    fn with_routing(
        chance: Chance,
        controls: &Controls,
        start: SampleTime,
        routing: &Routing,
    ) -> Self {
        let buses = Buses::new(routing, Track::latency()).expect("the wiring has no loop");
        let master = total_latency(routing.master);
        let late = master.next_multiple_of(BLOCK);
        Self {
            chance,
            music: Music::default(),
            brightness: Smooth::new(controls.brightness.fraction()),
            tracks: PerElement::default(),
            levels: PerBus::from_fn(|id| Smooth::new(level_of(id, controls, chance, start))),
            output_latency: buses.latency() + late,
            buses,
            master: EffectChain::new(routing.master),
            align: StereoDelay::new(late - master),
            output: StereoBlock::SILENCE,
        }
    }

    /// Renders the block that starts now. `events` are those of this block, in the order they
    /// apply.
    pub fn render(&mut self, now: Transport, events: &[TimedEvent], controls: &Controls) {
        let brightness = self.brightness.towards(controls.brightness.fraction()).to;
        self.render_tracks(now, events, brightness);

        self.music.transport = now;
        let end = now.after_block().time();
        let levels =
            PerBus::from_fn(|id| self.levels[id].towards(level_of(id, controls, self.chance, end)));
        self.buses.start_block();
        for (element, tracks) in self.tracks.iter_mut() {
            let bus = BusId::Element(element);
            for track in &mut tracks.0 {
                let fade = track.finish_block(&self.music);
                self.buses.add_track(bus, &track.out, fade);
                // The level of the element also applies to what its tracks send.
                for (to, amount) in track.sends() {
                    let gain = levels[bus].times(fade).scaled(amount);
                    self.buses.add_track(to, &track.out, gain);
                }
            }
        }
        self.buses.process(&self.music, &levels);

        self.output.clone_from(&self.buses.mix);
        self.master.process(&self.music, &mut self.output);
        self.align.process(&mut self.output);
    }

    /// The finished block, after the master's effects.
    #[must_use]
    pub const fn output(&self) -> &StereoBlock {
        &self.output
    }

    /// Samples by which [`output`](Self::output) is late, in whole blocks: what it holds belongs to
    /// the time this much earlier than the block rendered.
    #[must_use]
    pub const fn output_latency(&self) -> usize {
        self.output_latency
    }

    /// What reaches the master.
    #[must_use]
    pub const fn mix(&self) -> &StereoBlock {
        &self.buses.mix
    }

    /// Samples by which [`mix`](Self::mix) and every [`stem`](Self::stem) are late, in whole blocks.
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
            tracks.start_block(self.chance, now.time());
        }
        let mut rendered = 0;
        for timed in events {
            let at = (timed.time - now.time()) as usize;
            debug_assert!(at >= rendered && at < BLOCK, "events are out of order");
            self.render_until(at, &mut rendered, now, brightness);
            self.music.transport = now.at(timed.time);
            self.apply(timed.event, brightness);
        }
        self.render_until(BLOCK, &mut rendered, now, brightness);
    }

    fn render_until(&mut self, end: usize, rendered: &mut usize, now: Transport, brightness: f32) {
        if end == *rendered {
            return;
        }
        self.music.transport = now.at(now.time() + *rendered as u64);
        for (_, tracks) in self.tracks.iter_mut() {
            for track in &mut tracks.0 {
                track.render(*rendered..end, brightness, &self.music);
            }
        }
        *rendered = end;
    }

    fn apply(&mut self, event: Event, brightness: f32) {
        match event {
            // The transport already has the tempo.
            Event::Tempo(_) => {}
            Event::Harmony(plan) => self.music.harmony = plan,
            Event::Instrument {
                element,
                instrument,
                gradual,
            } => {
                let now = self.music.transport.time();
                let tracks = &mut self.tracks[element];
                match tracks.0.last_mut() {
                    Some(track) if gradual => track.morph_into(instrument, now),
                    _ => tracks.start(instrument, self.chance, now),
                }
            }
            Event::NoteOn(note) => {
                if let Some(track) = self.tracks[note.element].0.last_mut() {
                    track.note_on(note, brightness, &self.music);
                }
            }
            Event::NoteOff { element, id } => {
                for track in &mut self.tracks[element].0 {
                    track.note_off(id);
                }
            }
        }
    }
}

/// Gain of a bus at one moment.
fn level_of(id: BusId, controls: &Controls, chance: Chance, time: SampleTime) -> f32 {
    match id {
        BusId::Element(element) => gain(wander(controls.levels[element], element, chance, time)),
        BusId::Reverb => controls.reverb.fraction(),
        BusId::Echo => controls.echo.fraction(),
    }
}

/// The tracks of one element.
///
/// The last one plays new notes. The one before it is outgoing: it finishes its notes and is then
/// removed. Any others are fading out quickly.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Tracks(Vec<Track>);

impl Tracks {
    /// Tracks that have room without allocating memory: one that plays, one that is outgoing and
    /// two that fade out quickly. More need several changes of instrument within half a second.
    const ROOM: usize = 4;

    /// Gives later notes to this instrument. The previous track becomes the outgoing one, and a
    /// track that was still outgoing has to make room for it. If that one has this instrument, it
    /// comes back instead, with the notes it still plays.
    fn start(&mut self, instrument: InstrumentId, chance: Chance, now: SampleTime) {
        if let Some((_, outgoing)) = self.0.split_last_mut() {
            let returning = |track: &Track| track.id == instrument && !track.is_fading_out();
            if let Some(index) = outgoing.iter().position(returning) {
                self.0[index..].rotate_left(1);
                return;
            }
            outgoing.iter_mut().for_each(Track::fade_out);
        }
        self.0.push(Track::new(instrument, chance, now));
    }

    /// Removes outgoing tracks that are over, empties the others for a new block and makes room for
    /// new ones, which only the first block of an engine has to do.
    fn start_block(&mut self, chance: Chance, now: SampleTime) {
        let mut remaining = self.0.len();
        self.0.retain(|track| {
            remaining -= 1;
            remaining == 0 || !track.is_over()
        });
        for track in &mut self.0 {
            track.out.clear();
            track.tune(chance, now);
        }
        self.0.reserve(Self::ROOM.saturating_sub(self.0.len()));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        routing::{Destination, Route},
        *,
    };
    use crate::{
        audio::Gain,
        effects::{EchoSettings, EffectSettings, LimiterSettings, NoteValue, SlotSettings},
        element::Element,
        event::{Note, NoteId, Velocity},
        harmony::Pitch,
        scenes::{Amount, ControlChange, LevelRange, Scene},
        test_sound::{level_at, noise, peak, run_chain, scaled, sine, steepest_step},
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
            let mut controls = Scene::Everyday.controls();
            controls.apply(drone_level(level)).expect("a valid level");
            Self {
                mixer: Mixer::new(Chance::new(1), &controls, SampleTime(0)),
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
        let mut desk = Desk::new(1000);
        // Its attack is the quickest.
        let instrument = Event::Instrument {
            element: Element::Drone,
            instrument: InstrumentId::Rubber,
            gradual: false,
        };
        desk.block(&[(0, instrument), (37, note_on(1))]);
        let heard = desk.mixer.stem(DRONE).left;
        assert_eq!(heard.iter().position(|&s| s != 0.0), Some(37));
    }

    #[test]
    fn events_within_a_block_leave_other_sound_alone() {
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
        let [whole, divided] = [&[][..], &[(37, note_off(9)), (90, note_off(9))]].map(|events| {
            let mut desk = Desk::new(1000);
            desk.block(&[(0, noise), (0, note)]);
            let mut heard = Vec::new();
            for _ in 0..1000 {
                desk.block(events);
                heard.extend(desk.mixer.stem(BusId::Element(Element::Noise)).left);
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
        desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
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
    fn level_scales_the_element_and_its_sends() {
        let peaks = [500, 1000].map(|level| {
            let mut desk = Desk::new(level);
            desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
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
        desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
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
        let tracks = |desk: &Desk| desk.mixer.tracks[Element::Drone].0.len();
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
            let tracks = &desk.mixer.tracks[Element::Drone].0;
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
        assert!((second_partial(&desk) - f32::midpoint(from, to)).abs() < 0.002);
        desk.listen(91, DRONE);
        assert_eq!(second_partial(&desk), to);
        assert!(desk.listen(1, DRONE) > 1e-3, "the held note went along");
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
        assert_eq!(desk.mixer.tracks[Element::Drone].0.len(), 1);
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
                heard.extend(desk.mixer.stem(DRONE).left);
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
        heard.extend(desk.mixer.stem(DRONE).left);
        let tracks = |desk: &Desk| desk.mixer.tracks[Element::Drone].0.len();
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
        desk.mixer = Mixer::with_routing(chance, &desk.controls, SampleTime(0), routing);
        // An echo first fades to the distance that suits the tempo.
        desk.listen(2, DRONE);
        desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
        let [mut mix, mut output, mut missing] = [(); 3].map(|()| Vec::new());
        while output.len() < HEARD + desk.mixer.output_latency() {
            mix.extend(desk.mixer.mix().left);
            output.extend(desk.mixer.output().left);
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

    #[test]
    fn effects_that_look_ahead_leave_everything_in_step() {
        // Far below its ceiling, a limiter does nothing but look ahead.
        const AHEAD: SlotSettings = SlotSettings::only(EffectSettings::Limiter(LimiterSettings {
            ceiling: 1_000.0,
            release: 1.0,
        }));
        const ECHO: SlotSettings = SlotSettings::only(EffectSettings::Echo(EchoSettings {
            interval: NoteValue::Eighth,
            feedback: 0.5,
        }));
        const PADS: BusId = BusId::Element(Element::Pads);

        /// The drone reaches the master directly, through the echo, and through the reverb, which
        /// the echo feeds as well. The pads' bus serves as a group for the echo.
        const fn wire(id: BusId, effects: [&'static [SlotSettings]; 4]) -> Route {
            let [drone, echo, reverb, group] = effects;
            let (effects, destination, sends): (_, _, &[_]) = match id {
                DRONE => (drone, Destination::Master, &[(PADS, 0.5)]),
                BusId::Echo => (echo, Destination::Bus(PADS), &[(BusId::Reverb, 0.3)]),
                BusId::Reverb => (reverb, Destination::Master, &[]),
                PADS => (group, Destination::Master, &[]),
                BusId::Element(_) => (&[], Destination::Master, &[]),
            };
            Route {
                effects,
                destination,
                sends,
            }
        }
        let plain = Routing {
            bus: |id| wire(id, [&[], &[ECHO], &[], &[]]),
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
        for id in [BusId::Reverb, BusId::Echo] {
            let mut level = |frequency| {
                let heard = run_chain(mixer.buses.effects_mut(id), sine(frequency, 12.0));
                level_at(&heard.left[480_000..], frequency)
            };
            assert!(level(50.0) < level(400.0) - 20.0);
        }
    }

    #[test]
    fn master_leaves_normal_levels_alone_and_catches_overload() {
        let mut master = Desk::new(1000).mixer.master;
        let normal = run_chain(&mut master, scaled(sine(300.0, 1.0), 0.25));
        let level = level_at(&normal.left[4_800..], 300.0);
        assert!((level - 20.0 * 0.25_f64.log10()).abs() < 0.05, "{level}");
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
