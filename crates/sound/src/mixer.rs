//! What moves in the graph while the instruments play: with the controls, or slowly by itself.

#[cfg(test)]
mod tests;

use soundscape_engine::{
    WrittenBlock,
    audio::BLOCK,
    chance::Chance,
    element::{Element, PerElement},
    mixer::{BusId, Smooth, level_of, room},
    scenes::Controls,
    time::SampleTime,
};

use crate::{arrangement::Message, dial::Dial, graph};

/// Follows the music and says what the core has to be told.
#[derive(Debug)]
pub(crate) struct Mixer {
    chance: Chance,
    levels: PerElement<(Smooth, Dial)>,
    /// Lowers the mix ahead of the master while many sliders are far up.
    room: (Smooth, Dial),
}

impl Mixer {
    /// Every control is at its value already.
    pub(crate) fn new(chance: Chance, controls: &Controls, now: SampleTime) -> Self {
        Self {
            chance,
            levels: PerElement::from_fn(|element| {
                let level = level_of(BusId::Element(element), controls, chance, now);
                (Smooth::new(level), Dial::gain(graph::level(element)))
            }),
            room: (Smooth::new(room(&controls.levels)), Dial::gain(graph::ROOM)),
        }
    }

    /// Goes on to the end of a block.
    pub(crate) fn follow(&mut self, block: &WrittenBlock<'_>, mut send: impl FnMut(Message)) {
        let controls = &block.controls;
        let end = block.start.time() + BLOCK as u64;
        for element in Element::ALL {
            let (level, dial) = &mut self.levels[element];
            let target = level_of(BusId::Element(element), controls, self.chance, end);
            let message = dial.set(level.towards(target).to);
            message.into_iter().for_each(&mut send);
        }
        let (gain, dial) = &mut self.room;
        let message = dial.set(gain.towards(room(&controls.levels)).to);
        message.into_iter().for_each(send);
    }
}
