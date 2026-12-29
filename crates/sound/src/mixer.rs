//! What moves in the graph while the instruments play: with the controls, or slowly by itself.

#[cfg(test)]
mod heard;
#[cfg(test)]
mod tests;

use crate::{
    arrangement::Message,
    bands::{self, Movement},
    dial::Dial,
    echoes::Interval,
    graph,
    master::INTO_SATURATION,
    usual,
};
use soundscape_engine::{
    WrittenBlock,
    audio::BLOCK,
    chance::Chance,
    echo::ShortEcho,
    element::Element,
    mixer::{BusId, ECHO_FADE, Glide, Smooth, level_of, ping_pong, room},
    scenes::Controls,
    time::SampleTime,
};

/// Seconds in which the others give the lows to the bass when it is switched on, or take them back.
const BASS_CHANGE: f32 = 10.0;

/// Follows the music and says what the core has to be told.
#[derive(Debug)]
pub(crate) struct Mixer {
    chance: Chance,
    /// How far the low cuts are up, from 0 to 1.
    bass: Glide,
    buses: Vec<Bus>,
    /// The short echo that the composer chose last.
    short_echo: ShortEcho,
    /// How much of what tracks send to the ping-pong echo and not to the other one, from 0 to 1.
    ping_pong: Glide,
    /// Lowers the mix ahead of the master while many sliders are far up.
    room: (Smooth, Dial),
}

/// What moves in a bus.
#[derive(Debug)]
struct Bus {
    id: BusId,
    equalizer: Movement,
    /// The time of its repeats.
    interval: Option<Interval>,
    /// Without what makes up for its equalizer.
    level: f32,
    smooth: Smooth,
    gain: Dial,
    /// The same for the usual level of the mix.
    known: Dial,
}

impl Mixer {
    /// Every control is at its value already.
    pub(crate) fn new(chance: Chance, controls: &Controls, now: SampleTime) -> Self {
        let bus = |(number, id)| {
            let level = level_of(id, controls, chance, now);
            Bus {
                id,
                equalizer: Movement::of(id),
                interval: graph::short_echo(id).map(|echo| Interval::new(id, echo)),
                level,
                smooth: Smooth::new(level),
                gain: Dial::gain(graph::level(id)),
                known: Dial::plain(graph::USUAL, usual::LEVEL.at(number)),
            }
        };
        Self {
            chance,
            bass: Glide::at(has_bass(controls)),
            buses: (0..).zip(graph::buses()).map(bus).collect(),
            short_echo: ShortEcho::default(),
            ping_pong: Glide::default(),
            room: (Smooth::new(room(&controls.levels)), Dial::gain(graph::ROOM)),
        }
    }

    pub(crate) const fn chance(&self) -> Chance {
        self.chance
    }

    /// Goes on to the end of a block.
    pub(crate) fn follow(&mut self, block: &WrittenBlock<'_>, mut send: impl FnMut(Message)) {
        let controls = &block.controls;
        let end = block.start.time() + BLOCK as u64;
        let bass = self.bass.towards(has_bass(controls), BASS_CHANGE, BLOCK);
        let target = ping_pong(self.short_echo);
        self.ping_pong.towards(target, ECHO_FADE, BLOCK);
        for bus in &mut self.buses {
            bus.level = bus
                .smooth
                .towards(level_of(bus.id, controls, self.chance, end))
                .to;
            // The others do not step back when a bass comes in.
            let louder = 10_f32.powf(bands::taken_by_bass(bus.id) * bass / 20.0);
            let level = bus.level * louder;
            let levels = [&mut bus.gain, &mut bus.known].map(|dial| dial.set(level));
            let now = block.start;
            let interval = bus.interval.as_mut();
            let time = interval.and_then(|interval| interval.follow(now.time(), now.tempo()));
            let messages = levels.into_iter().flatten().chain(time);
            messages.for_each(&mut send);
            bus.equalizer.follow(self.chance, end, bass, &mut send);
        }
        let (gain, dial) = &mut self.room;
        let message = dial.set(gain.towards(room(&controls.levels)).to * INTO_SATURATION);
        message.into_iter().for_each(send);
    }

    /// Moves the sends of the tracks to a short echo.
    pub(crate) const fn choose(&mut self, echo: ShortEcho) {
        self.short_echo = echo;
    }

    /// Lets them be there at once.
    pub(crate) fn begin_with(&mut self, echo: ShortEcho) {
        self.short_echo = echo;
        self.ping_pong = Glide::at(ping_pong(echo));
    }

    /// The short echo that gets more. Notes are tuned to it: out of step with the stronger one, they
    /// would lose their tone when it repeats them.
    pub(crate) fn stronger_echo(&self) -> ShortEcho {
        if self.ping_pong.value() < 0.5 {
            ShortEcho::Steady
        } else {
            ShortEcho::PingPong
        }
    }

    /// How much of the sound of an element gets to an effect at the end of the block, if notes have
    /// opened the sends to the short echoes this far.
    pub(crate) fn open(&self, element: Element, to: BusId, [steady, ping_pong]: [f32; 2]) -> f32 {
        let share = self.ping_pong.value();
        let open = match to {
            BusId::Echo => (1.0 - share) * steady,
            BusId::PingPongEcho => share * ping_pong,
            _ => 1.0,
        };
        self.buses[element as usize].level * open
    }
}

/// 1 if the bass is switched on, or 0. As for the composer, it does not matter how loud it is.
fn has_bass(controls: &Controls) -> f32 {
    f32::from(u8::from(controls.levels[Element::Bass].is_on()))
}
