//! Turns events into sound.
//!
//! The routing is fixed: tracks feed their element's bus and the shared effect buses, the echo
//! feeds the reverb, and everything meets in the mix, which the master turns into the output.
//! Every track and bus has an [`EffectChain`].

mod chains;
mod level;
mod track;

use serde::{Deserialize, Serialize};

use crate::{
    audio::{BLOCK, Gain, StereoBlock},
    chance::Chance,
    effects::{EffectChain, SlotSettings},
    element::{Element, PerElement},
    event::{Event, TimedEvent},
    instruments::InstrumentId,
    music::Music,
    scenes::Controls,
    time::SampleTime,
};
use level::{Smooth, gain, wander};
use track::Track;

/// How much of the echo also goes to the reverb.
const ECHO_TO_REVERB: f32 = 0.3;

/// A part of the mix that can be heard on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stem {
    /// One element, without its share of the shared effects.
    Element(Element),
    /// The shared reverb.
    Reverb,
    /// The shared echo.
    Echo,
}

impl Stem {
    /// Every stem. Together they add up to [`Mixer::mix`].
    pub fn all() -> impl Iterator<Item = Self> {
        let elements = Element::ALL.into_iter().map(Self::Element);
        elements.chain([Self::Reverb, Self::Echo])
    }
}

/// Every track and bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mixer {
    chance: Chance,
    music: Music,
    brightness: Smooth,
    elements: PerElement<ElementBus>,
    reverb: EffectBus,
    echo: EffectBus,
    master: EffectChain,
    #[serde(skip)]
    mix: StereoBlock,
    #[serde(skip)]
    output: StereoBlock,
}

impl Mixer {
    /// A silent mixer whose first block starts at `start`, with every control already at its value.
    #[must_use]
    pub fn new(chance: Chance, controls: &Controls, start: SampleTime) -> Self {
        Self {
            chance,
            music: Music::default(),
            brightness: Smooth::new(controls.brightness.fraction()),
            elements: PerElement::from_fn(|element| ElementBus {
                tracks: Vec::new(),
                level: Smooth::new(level_of(element, controls, chance, start)),
                effects: EffectChain::new(chains::element(element)),
                out: StereoBlock::SILENCE,
            }),
            reverb: EffectBus::new(chains::REVERB, controls.reverb.fraction()),
            echo: EffectBus::new(chains::ECHO, controls.echo.fraction()),
            master: EffectChain::new(chains::MASTER),
            mix: StereoBlock::SILENCE,
            output: StereoBlock::SILENCE,
        }
    }

    /// Renders the block that starts at `start`. `events` are those of this block, in the order
    /// they apply.
    pub fn render(&mut self, start: SampleTime, events: &[TimedEvent], controls: &Controls) {
        let brightness = self.brightness.towards(controls.brightness.fraction()).to;
        self.render_tracks(start, events, brightness);

        self.music.time = start;
        self.reverb.input.clear();
        self.echo.input.clear();
        self.mix.clear();
        for (element, bus) in self.elements.iter_mut() {
            let level = level_of(element, controls, self.chance, start + BLOCK as u64);
            let level = bus.level.towards(level);
            bus.mix_tracks(&self.music, level, &mut self.reverb, &mut self.echo);
            self.mix.add(&bus.out, Gain::constant(1.0));
        }
        self.echo.process(&self.music, controls.echo.fraction());
        self.reverb
            .input
            .add(&self.echo.out, Gain::constant(ECHO_TO_REVERB));
        self.reverb.process(&self.music, controls.reverb.fraction());
        self.mix.add(&self.echo.out, Gain::constant(1.0));
        self.mix.add(&self.reverb.out, Gain::constant(1.0));

        self.output.clone_from(&self.mix);
        self.master.process(&self.music, &mut self.output);
    }

    /// The finished block, after the master's effects.
    #[must_use]
    pub const fn output(&self) -> &StereoBlock {
        &self.output
    }

    /// The same block before the master's effects.
    #[must_use]
    pub const fn mix(&self) -> &StereoBlock {
        &self.mix
    }

    /// One part of [`mix`](Self::mix).
    #[must_use]
    pub fn stem(&self, stem: Stem) -> &StereoBlock {
        match stem {
            Stem::Element(element) => &self.elements[element].out,
            Stem::Reverb => &self.reverb.out,
            Stem::Echo => &self.echo.out,
        }
    }

    /// Renders every instrument, applying each event exactly on its sample.
    fn render_tracks(&mut self, start: SampleTime, events: &[TimedEvent], brightness: f32) {
        for (_, bus) in self.elements.iter_mut() {
            bus.start_block();
        }
        let mut rendered = 0;
        for timed in events {
            let at = (timed.time - start) as usize;
            debug_assert!(at >= rendered && at < BLOCK, "events are out of order");
            self.render_until(at, &mut rendered, start, brightness);
            self.music.time = timed.time;
            self.music.follow(&timed.event);
            self.apply(timed.event, brightness);
        }
        self.render_until(BLOCK, &mut rendered, start, brightness);
    }

    fn render_until(
        &mut self,
        end: usize,
        rendered: &mut usize,
        start: SampleTime,
        brightness: f32,
    ) {
        if end == *rendered {
            return;
        }
        self.music.time = start + *rendered as u64;
        for (_, bus) in self.elements.iter_mut() {
            for track in &mut bus.tracks {
                track.render(*rendered..end, brightness, &self.music);
            }
        }
        *rendered = end;
    }

    fn apply(&mut self, event: Event, brightness: f32) {
        match event {
            Event::Tempo(_) | Event::Harmony(_) => {}
            Event::Instrument {
                element,
                instrument,
            } => self.elements[element].start_instrument(instrument),
            Event::NoteOn(note) => {
                if let Some(track) = self.elements[note.element].tracks.last_mut() {
                    track.note_on(note, brightness, &self.music);
                }
            }
            Event::NoteOff { element, id } => {
                for track in &mut self.elements[element].tracks {
                    track.note_off(id);
                }
            }
        }
    }
}

/// Gain of an element at one moment.
fn level_of(element: Element, controls: &Controls, chance: Chance, time: SampleTime) -> f32 {
    gain(wander(controls.levels[element], element, chance, time))
}

/// One element: its tracks, level and effects.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ElementBus {
    /// The last one plays new notes. The one before it is outgoing: it finishes its notes and is
    /// then removed. Any others are fading out quickly.
    tracks: Vec<Track>,
    level: Smooth,
    effects: EffectChain,
    #[serde(skip)]
    out: StereoBlock,
}

impl ElementBus {
    /// Gives later notes to this instrument. The previous one becomes the outgoing track, and a
    /// track that was still outgoing has to make room for it.
    fn start_instrument(&mut self, instrument: InstrumentId) {
        if let Some((_, outgoing)) = self.tracks.split_last_mut() {
            outgoing.iter_mut().for_each(Track::fade_out);
        }
        self.tracks.push(Track::new(instrument));
    }

    /// Removes outgoing tracks that are over and empties the others for a new block.
    fn start_block(&mut self) {
        let mut remaining = self.tracks.len();
        self.tracks.retain(|track| {
            remaining -= 1;
            remaining == 0 || !track.is_over()
        });
        for track in &mut self.tracks {
            track.out.clear();
        }
    }

    /// Adds the rendered tracks to this bus and sends their share to the shared effects.
    fn mix_tracks(
        &mut self,
        music: &Music,
        level: Gain,
        reverb: &mut EffectBus,
        echo: &mut EffectBus,
    ) {
        self.out.clear();
        for track in &mut self.tracks {
            let level = level.times(track.finish_block(music));
            let profile = track.profile();
            self.out.add(&track.out, level);
            reverb
                .input
                .add(&track.out, level.scaled(profile.reverb_send));
            echo.input.add(&track.out, level.scaled(profile.echo_send));
        }
        self.effects.process(music, &mut self.out);
    }
}

/// A shared effect that tracks send part of their sound to.
///
/// It returns only what its effects make of that sound.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct EffectBus {
    effects: EffectChain,
    level: Smooth,
    #[serde(skip)]
    input: StereoBlock,
    #[serde(skip)]
    out: StereoBlock,
}

impl EffectBus {
    fn new(effects: &[SlotSettings], level: f32) -> Self {
        Self {
            effects: EffectChain::new(effects),
            level: Smooth::new(level),
            input: StereoBlock::SILENCE,
            out: StereoBlock::SILENCE,
        }
    }

    fn process(&mut self, music: &Music, level: f32) {
        let level = self.level.towards(level);
        self.out.clear();
        self.effects.process(music, &mut self.input);
        self.out.add(&self.input, level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        event::{Note, NoteId, Velocity},
        harmony::Pitch,
        scenes::{Amount, ControlChange, LevelRange, Scene},
        test_sound::{level_at, noise, run_chain, scaled, sine, steepest_step},
    };

    const DRONE: Stem = Stem::Element(Element::Drone);

    struct Desk {
        mixer: Mixer,
        controls: Controls,
        time: SampleTime,
    }

    impl Desk {
        /// A mixer whose drone starts at this level.
        fn new(level: u16) -> Self {
            let mut controls = Scene::Everyday.controls();
            controls.apply(drone_level(level)).expect("a valid level");
            Self {
                mixer: Mixer::new(Chance::new(1), &controls, SampleTime(0)),
                controls,
                time: SampleTime(0),
            }
        }

        /// Renders one block with events at these offsets.
        fn block(&mut self, events: &[(u64, Event)]) {
            let timed = |&(offset, event): &(u64, Event)| TimedEvent {
                time: self.time + offset,
                event,
            };
            let events: Vec<_> = events.iter().map(timed).collect();
            self.mixer.render(self.time, &events, &self.controls);
            self.time = self.time + BLOCK as u64;
        }

        /// Renders this many seconds and returns the peak of one stem.
        fn listen(&mut self, seconds: usize, stem: Stem) -> f32 {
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
        };
        desk.block(&[(0, instrument), (37, note_on(1))]);
        let heard = desk.mixer.stem(DRONE).left;
        assert_eq!(heard.iter().position(|&s| s != 0.0), Some(37));
    }

    #[test]
    fn stems_add_up_to_the_mix() {
        let mut desk = Desk::new(800);
        desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
        desk.listen(3, DRONE);
        assert!(desk.mixer.stem(Stem::Echo).peak() > 0.0);
        assert!(desk.mixer.stem(Stem::Reverb).peak() > 0.0);
        let mut sum = StereoBlock::SILENCE;
        for stem in Stem::all() {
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
            [DRONE, Stem::Echo].map(|stem| desk.listen(2, stem))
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
        assert!(desk.listen(1, Stem::Echo) > 1e-4);
    }

    #[test]
    fn new_instrument_takes_new_notes_while_the_old_one_finishes() {
        let mut desk = Desk::new(1000);
        desk.block(&[(0, INSTRUMENT), (0, note_on(1))]);
        let full = desk.listen(2, DRONE);
        desk.block(&[(5, INSTRUMENT), (5, note_off(1)), (5, note_on(2))]);
        let tracks = |desk: &Desk| desk.mixer.elements[Element::Drone].tracks.len();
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
        for id in 1..=2 {
            desk.block(&[(5, INSTRUMENT), (5, note_on(id))]);
            desk.listen(8, DRONE);
        }
        let mut heard = record(&mut desk);
        let usual = steepest_step(&heard);
        desk.block(&[(5, INSTRUMENT), (5, note_on(3))]);
        heard.extend(desk.mixer.stem(DRONE).left);
        let tracks = |desk: &Desk| desk.mixer.elements[Element::Drone].tracks.len();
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

    #[test]
    fn only_drone_and_bass_lose_their_width_in_the_lows() {
        let mut mixer = Desk::new(1000).mixer;
        for (element, bus) in mixer.elements.iter_mut() {
            let left_only = sine(50.0, 1.0).map(|mut block| {
                block.right = StereoBlock::SILENCE.right;
                block
            });
            let heard = run_chain(&mut bus.effects, left_only);
            let [left, right] = [&heard.left, &heard.right].map(|side| level_at(side, 50.0));
            let is_mono = (left - right).abs() < 1.0;
            let owns_the_lows = matches!(element, Element::Drone | Element::Bass);
            assert_eq!(is_mono, owns_the_lows, "{element:?}: {left} {right}");
        }
    }

    #[test]
    fn shared_effects_get_no_deep_bass() {
        let mut mixer = Desk::new(1000).mixer;
        for bus in [&mut mixer.reverb, &mut mixer.echo] {
            let mut level = |frequency| {
                let heard = run_chain(&mut bus.effects, sine(frequency, 12.0));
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
