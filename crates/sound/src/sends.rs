//! What tracks give to the shared effects.

use soundscape_engine::{
    audio::BLOCK, chance::Chance, instruments::Turn, mixer::BusId, time::SampleTime,
};
use tonemill::{graph::EdgeId, unit::Ratio};

use crate::{arrangement::Message, dial::Dial, graph::Place};

/// Ticks for which the amount stays as it is. It drifts with the settings of the instrument, which
/// hardly move in 85 ms.
const STAYS: u64 = 32 * BLOCK as u64;

/// How much more a track sends to the long echo than to the short ones. The repeats of a phrase come
/// back among other notes, which would cover them. With 1.0 they are 9 to 13 dB below the phrase.
const LONG: f32 = 2.5;

/// The most that goes there, so that no repeat is louder than its note, wherever the control is.
const MOST_LONG: f32 = 0.85;

/// How much of an instrument that sends this much to echoes gets to the long one.
pub(crate) fn to_long_echo(amount: f32) -> f32 {
    (LONG * amount).min(MOST_LONG)
}

/// The sends of a track. They follow the level of its element, because they lead past that.
#[derive(Debug)]
pub(crate) struct Sends {
    dials: Vec<(BusId, EdgeId, Dial)>,
    /// How much the instrument sends to echoes, and the stretch of [`STAYS`] ticks that this is for.
    amount: Option<(u64, f32)>,
}

impl Sends {
    /// Those of a new track.
    pub(crate) fn new(place: Place, is_in_phrase: bool) -> Self {
        let long = is_in_phrase.then_some(BusId::LongEcho);
        let ids = [BusId::Echo, BusId::PingPongEcho].into_iter().chain(long);
        let dials = ids.map(|id| {
            let edge = place.send(id);
            (id, edge, Dial::gain(edge))
        });
        Self {
            dials: dials.collect(),
            amount: None,
        }
    }

    /// Goes to where they are in this block. `turn` says what the instrument is at a moment, and
    /// `open` how much of its sound gets to a bus.
    pub(crate) fn follow(
        &mut self,
        chance: Chance,
        now: SampleTime,
        turn: impl FnOnce(SampleTime) -> Turn,
        open: impl Fn(BusId) -> f32,
        send: impl FnMut(Message),
    ) {
        let stretch = now.0 / STAYS;
        let amount = match self.amount {
            Some((of, amount)) if of == stretch => amount,
            _ => {
                let time = SampleTime(stretch * STAYS);
                turn(time).profile(chance, time).echo_send
            }
        };
        self.amount = Some((stretch, amount));
        let dials = self.dials.iter_mut();
        let messages = dials.filter_map(|(id, _, dial)| {
            let amount = match id {
                BusId::LongEcho => to_long_echo(amount),
                _ => amount,
            };
            dial.set(amount * open(*id))
        });
        messages.for_each(send);
    }

    /// Computes the amount again, because the instrument has changed.
    pub(crate) fn instrument_changed(&mut self) {
        self.amount = None;
    }

    /// Each with the gain that the core knows.
    pub(crate) fn known(&self) -> impl Iterator<Item = (BusId, EdgeId, Ratio)> {
        let dials = self.dials.iter();
        dials.map(|(id, edge, dial)| (*id, *edge, Ratio(dial.told().into())))
    }

    /// Forgets the one to a bus, whose edge is gone.
    pub(crate) fn forget(&mut self, id: BusId) {
        self.dials.retain(|(other, ..)| *other != id);
    }

    /// Lets go of all, because they fade out by themselves.
    pub(crate) fn let_go(&mut self) {
        self.dials.clear();
    }
}
