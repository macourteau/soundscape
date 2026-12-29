//! What tracks give to the shared effects.

use soundscape_engine::{
    audio::BLOCK, chance::Chance, instruments::Turn, mixer::BusId, time::SampleTime,
};
use tonemill::{graph::EdgeId, unit::Ratio};

use crate::{arrangement::Message, dial::Dial, graph::Place};

/// Ticks for which the amounts stay as they are. They drift with the settings of the instrument, which
/// hardly move in 85 ms.
const STAYS: u64 = 32 * BLOCK as u64;

/// How much more a track sends to the long echo than to the short ones. The repeats of a phrase come
/// back among other notes, which would cover them. With 1.0 they are 9 to 13 dB below the phrase.
const LONG: f32 = 2.2;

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
    /// How much the instrument sends to echoes and to the reverb, and the stretch of [`STAYS`] ticks
    /// that this is for.
    amounts: Option<(u64, [f32; 2])>,
}

impl Sends {
    /// Those of a new track.
    pub(crate) fn new(place: Place, is_in_phrase: bool) -> Self {
        let long = is_in_phrase.then_some(BusId::LongEcho);
        let ids = [BusId::Reverb, BusId::Echo, BusId::PingPongEcho];
        let ids = ids.into_iter().chain(long);
        let dials = ids.map(|id| {
            let edge = place.send(id);
            (id, edge, Dial::gain(edge))
        });
        Self {
            dials: dials.collect(),
            amounts: None,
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
        let amounts = match self.amounts {
            Some((of, amounts)) if of == stretch => amounts,
            _ => {
                let time = SampleTime(stretch * STAYS);
                let profile = turn(time).profile(chance, time);
                [profile.echo_send, profile.reverb_send]
            }
        };
        self.amounts = Some((stretch, amounts));
        let [to_echoes, to_reverb] = amounts;
        let dials = self.dials.iter_mut();
        let messages = dials.filter_map(|(id, _, dial)| {
            let amount = match id {
                BusId::Reverb => to_reverb,
                BusId::LongEcho => to_long_echo(to_echoes),
                _ => to_echoes,
            };
            dial.set(amount * open(*id))
        });
        messages.for_each(send);
    }

    /// Computes the amounts again, because the instrument has changed.
    pub(crate) fn instrument_changed(&mut self) {
        self.amounts = None;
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
