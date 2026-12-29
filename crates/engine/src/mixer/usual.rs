//! How loud the music usually is.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use super::routing::{BusId, PerBus};
use crate::{
    audio::{Rate, SAMPLE_RATE, flush},
    dsp::{FLAT, StateVariable},
    effects::mean_square,
};

/// A sound this much weaker than the usual level, as a share of its power, is a pause: 20 dB.
const PAUSE: f32 = 0.01;

/// How much more a block counts than the mean of all before it while the memory of a bus fills. Music
/// opens with a swell, and so does an element that is switched on. A plain mean would lag behind it,
/// and the gain would dip by up to 2 dB.
const OPENING: f32 = 3.0;

/// The power that a mix of buses usually has, at the levels of this moment.
///
/// It is not measured behind the levels, where it would take its time to notice that a slider has
/// moved. It is computed: from the usual power of every bus before its level, and the level as it
/// is. So it follows a slider at once.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsualLevel {
    /// The share of a usual power that a block replaces once the memory is full.
    share: f32,
    members: PerBus<Option<Member>>,
    /// The low cut of all of them together.
    low_cut: StateVariable,
}

/// What is known of one bus, all of it before the level of the bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Member {
    highs: Highs,
    /// The power of this block.
    power: f32,
    /// The mean power over the memory.
    usual: f32,
    /// Blocks remembered since its level was last 0.
    remembered: u32,
}

/// What a block has to be compared with.
#[derive(Debug, Clone, Copy)]
pub struct Usual {
    /// The usual mean square of both channels.
    pub power: f32,
    /// That of the block.
    pub(super) now: f32,
    /// Whether the block is much weaker, so that it says nothing of how loud the music is.
    pub is_pause: bool,
}

impl UsualLevel {
    /// The mean goes over so many seconds, in blocks of so many ticks. What lies below the low cut,
    /// in hertz, does not count.
    #[must_use]
    pub fn new(
        low_cut: f32,
        seconds: f32,
        ticks: f64,
        rate: Rate,
        is_member: impl Fn(BusId) -> bool,
    ) -> Self {
        let member = |id| {
            is_member(id).then(|| Member {
                highs: Highs::new(low_cut, ticks),
                power: 0.0,
                usual: 0.0,
                remembered: 0,
            })
        };
        Self {
            share: ticks as f32 / (seconds * SAMPLE_RATE as f32),
            members: PerBus::from_fn(member),
            low_cut: StateVariable::new(low_cut, FLAT, rate),
        }
    }

    pub(super) fn has(&self, id: BusId) -> bool {
        self.members[id].is_some()
    }

    /// Measures what a bus plays in this block, before its level. One that is not measured is as
    /// loud as in the block before.
    pub fn measure(&mut self, id: BusId, left: &[f32], right: &[f32]) {
        if let Some(member) = &mut self.members[id] {
            member.power = member.highs.power(left, right);
        }
    }

    /// Takes the block into account once every bus is measured. `sum` is that of all of them, behind
    /// their levels, and is used up.
    pub fn follow(&mut self, sum: [&mut [f32]; 2], level: impl Fn(BusId) -> f32) -> Usual {
        // The mean is not enough here. For a single block, the power without the lows can only be
        // told from the sound without them.
        let [left, right] = sum;
        for (left, right) in left.iter_mut().zip(&mut *right) {
            [*left, *right] = self.low_cut.high([*left, *right]);
        }
        self.low_cut.flush();
        let now = mean_square(left, right);
        let usual = self.at(&level);
        // Otherwise the first note after a pause would meet a level that is far too low.
        let is_pause = now <= PAUSE * usual;
        if !is_pause {
            self.remember(&level);
        }
        Usual {
            power: self.at(level),
            now,
            is_pause,
        }
    }

    /// The power to expect at these levels.
    fn at(&self, level: impl Fn(BusId) -> f32) -> f32 {
        let powers = BusId::all().filter_map(|id| {
            let member = self.members[id].as_ref()?;
            let level = level(id);
            Some(member.usual.max(0.0) * level * level)
        });
        powers.sum()
    }

    /// Moves the usual power of every bus on by this block.
    ///
    /// An element at 0 plays nothing, so its bus says nothing about how loud it will be. When the
    /// level rises again, its memory fills as at the start of the music. It counts from that moment
    /// and not from the first note, so the pauses of an element whose notes are rare belong to it.
    fn remember(&mut self, level: impl Fn(BusId) -> f32) {
        for id in BusId::all() {
            if let Some(member) = &mut self.members[id] {
                member.remembered = if level(id) > 0.0 {
                    member.remembered.saturating_add(1)
                } else {
                    0
                };
                let share = (OPENING / member.remembered as f32).clamp(self.share, 1.0);
                member.usual = flush(member.usual + (member.power - member.usual) * share);
            }
        }
    }
}

/// Measures the power of what is left of a sound without its lows. It looks for these at a low
/// rate, so that there can be one for every bus. In the long steps of a graph at 8 kHz that rate is
/// so low that tones around the cutoff count up to 1.6 dB too much.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Highs {
    lows: StateVariable,
}

impl Highs {
    /// Frames in a block.
    const FRAMES: usize = 8;

    /// The cutoff is in hertz, up to a few hundred. Each block has so many ticks.
    fn new(cutoff: f32, ticks: f64) -> Self {
        let frame = ticks / Self::FRAMES as f64 / f64::from(SAMPLE_RATE);
        let warped = (PI * f64::from(cutoff) * frame).tan();
        Self {
            lows: StateVariable::from_prototype(warped, 1.0 / f64::from(FLAT)),
        }
    }

    /// The mean square of both channels in this block, less that of the lows. The filter is late, so
    /// it can be below 0; only its mean is right: over time, the power of what a low-pass and a
    /// high-pass of the same cutoff keep add up to the whole.
    fn power(&mut self, left: &[f32], right: &[f32]) -> f32 {
        let mut power = 0.0;
        for frame in 0..Self::FRAMES {
            let means = [left, right].map(|side| {
                let [start, end] = [frame, frame + 1].map(|at| at * side.len() / Self::FRAMES);
                let mean = side[start..end].iter().sum::<f32>() / (end - start) as f32;
                f64::from(mean)
            });
            let [_, low] = self.lows.step(means);
            power += low.iter().map(|low| low * low).sum::<f64>();
        }
        self.lows.flush();
        mean_square(left, right) - (power / (2 * Self::FRAMES) as f64) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::{BLOCK, Rate},
        test_sound::sine,
    };

    #[test]
    fn lows_and_the_rest_add_up_to_the_whole() {
        // Between them, the filters must neither lose nor count anything twice, or the bass would
        // move the threshold away from what is measured.
        for hertz in [40.0, 100.0, 250.0, 3_000.0] {
            let mut highs = Highs::new(100.0, BLOCK as f64);
            let mut cut = StateVariable::new(100.0, FLAT, Rate::CLOCK);
            let (mut computed, mut measured) = (0.0, 0.0);
            for mut block in sine(hertz, 4.0) {
                computed += highs.power(&block.left, &block.right);
                for (left, right) in block.left.iter_mut().zip(&mut block.right) {
                    [*left, *right] = cut.high([*left, *right]);
                }
                measured += mean_square(&block.left, &block.right);
            }
            let wrong = 10.0 * (computed / measured).log10();
            assert!(wrong.abs() < 0.2, "{hertz} Hz: {wrong} dB");
        }
    }
}
