//! What moves in the graph while the instruments play: with the controls, or slowly by itself.

#[cfg(test)]
mod heard;
#[cfg(test)]
mod tests;

use soundscape_engine::{
    WrittenBlock,
    audio::BLOCK,
    chance::Chance,
    element::{Element, PerElement},
    mixer::{BusId, Glide, Smooth, level_of, room},
    scenes::Controls,
    time::SampleTime,
};

use crate::{
    arrangement::Message,
    bands::{self, Movement},
    dial::Dial,
    graph,
};

/// Seconds in which the others give the lows to the bass when it is switched on, or take them back.
const BASS_CHANGE: f32 = 10.0;

/// Follows the music and says what the core has to be told.
#[derive(Debug)]
pub(crate) struct Mixer {
    chance: Chance,
    /// How far the low cuts are up, from 0 to 1.
    bass: Glide,
    equalizers: PerElement<Movement>,
    levels: PerElement<(Smooth, Dial)>,
    /// Lowers the mix ahead of the master while many sliders are far up.
    room: (Smooth, Dial),
}

impl Mixer {
    /// Every control is at its value already.
    pub(crate) fn new(chance: Chance, controls: &Controls, now: SampleTime) -> Self {
        Self {
            chance,
            bass: Glide::at(has_bass(controls)),
            equalizers: PerElement::from_fn(|element| {
                Movement::of(element, graph::equalized(element))
            }),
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
        let bass = self.bass.towards(has_bass(controls), BASS_CHANGE, BLOCK);
        for element in Element::ALL {
            let (level, dial) = &mut self.levels[element];
            let target = level_of(BusId::Element(element), controls, self.chance, end);
            // The others do not step back when a bass comes in.
            let made_up = 10_f32.powf(bands::taken_by_bass(element) * bass / 20.0);
            let message = dial.set(level.towards(target).to * made_up);
            message.into_iter().for_each(&mut send);
            self.equalizers[element].follow(self.chance, end, bass, &mut send);
        }
        let (gain, dial) = &mut self.room;
        let message = dial.set(gain.towards(room(&controls.levels)).to);
        message.into_iter().for_each(send);
    }
}

/// 1 if the bass is switched on, or 0. As for the composer, it does not matter how loud it is.
fn has_bass(controls: &Controls) -> f32 {
    f32::from(u8::from(controls.levels[Element::Bass].is_on()))
}
