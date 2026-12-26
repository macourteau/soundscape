use serde::{Deserialize, Serialize};

use super::Glide;
use crate::audio::{SAMPLE_RATE, flush};

/// 100 dB below full level.
const SILENT: f32 = 1e-5;

/// Share of the full level at which the attack ends, and the share of its [`Glide`]'s time needed
/// to get there.
const ATTACKED: f32 = 0.95;
const ATTACK_TIME: f32 = 0.714;

/// The shape of an [`Envelope`]: times in seconds and a level.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Adsr {
    /// Until 95% of the full level is reached.
    pub(crate) attack: f32,
    /// From there until the level is within 1% of the sustained one.
    pub(crate) decay: f32,
    /// The level that is held, from 0 to 1.
    pub(crate) sustain: f32,
    /// From the release until 1% is left.
    pub(crate) release: f32,
    /// How much the level falls from the end of the attack on, as when a string is let go, from 0
    /// to 1. At 0 it goes on rising for a while after a quick attack, to more than its full level.
    pub(crate) pluck: f32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Stage {
    Attack,
    /// On the way to the sustained level, or there.
    Decay,
    /// Released, or never started.
    #[default]
    Release,
    /// Released, and quickly, because another note takes over.
    GiveWay {
        /// How long it takes to fall to its tail.
        seconds: f32,
        /// The level of the tail, which fades as after any other release.
        tail: f32,
    },
}

/// A level that follows attack, decay, sustain and release without corners.
///
/// Soft enough for slow swells and quick enough for plucks. It is computed once per stretch of
/// time; the caller draws a straight line between two levels.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Envelope {
    shape: Adsr,
    stage: Stage,
    level: Glide,
}

impl Envelope {
    /// Starts the attack from the present level, so that restarting it cannot click.
    pub(crate) fn start(&mut self, shape: Adsr) {
        self.shape = shape;
        self.stage = Stage::Attack;
    }

    /// Starts the release.
    pub(crate) fn release(&mut self) {
        self.stage = Stage::Release;
    }

    /// Starts a release that falls to a share of the present level in this many seconds. Only that
    /// tail fades in the usual time. If it gives way already, no tail is left.
    pub(crate) fn give_way(&mut self, seconds: f32, share: f32) {
        let share = if self.gives_way() { 0.0 } else { share };
        let tail = share * self.level();
        self.stage = Stage::GiveWay { seconds, tail };
    }

    pub(crate) const fn gives_way(&self) -> bool {
        matches!(self.stage, Stage::GiveWay { .. })
    }

    /// Changes the level that is held. The envelope moves there as slowly as it decays.
    pub(crate) fn hold_at(&mut self, sustain: f32) {
        self.shape.sustain = sustain;
    }

    /// The present level, from 0 to 1.
    pub(crate) const fn level(&self) -> f32 {
        self.level.value()
    }

    /// Moves on by some ticks and returns the level then.
    pub(crate) fn advance(&mut self, ticks: usize) -> f32 {
        let attack = match self.stage {
            Stage::Attack => self.attack(ticks),
            _ => 0,
        };
        let (target, seconds) = match &mut self.stage {
            Stage::Attack => return self.level(),
            Stage::Decay => (self.shape.sustain, self.shape.decay),
            Stage::Release => (0.0, self.shape.release),
            Stage::GiveWay { seconds, tail } => {
                let time = ticks as f32 / SAMPLE_RATE as f32;
                *tail = flush(*tail * (-4.6 * time / self.shape.release).exp());
                (*tail, *seconds)
            }
        };
        self.level.towards(target, seconds, ticks - attack);
        if self.is_silent() {
            self.level = Glide::default();
        }
        self.level()
    }

    /// Moves on by some ticks or to the end of the attack, and returns how many those are.
    ///
    /// The level still rises then, and in a quick attack it rises fast. If the decay started some
    /// ticks later, it would start from a slower rise and the whole note would be quieter.
    fn attack(&mut self, ticks: usize) -> usize {
        let after = |ticks| {
            let mut level = self.level;
            level.towards(1.0, self.shape.attack / ATTACK_TIME, ticks);
            level
        };
        let (mut before, mut end) = (0, ticks);
        if after(ticks).value() > ATTACKED {
            self.stage = Stage::Decay;
            while end - before > 1 {
                let middle = before.midpoint(end);
                if after(middle).value() > ATTACKED {
                    end = middle;
                } else {
                    before = middle;
                }
            }
        }
        self.level = after(end);
        if self.stage == Stage::Decay {
            let Adsr {
                decay,
                sustain,
                pluck,
                ..
            } = self.shape;
            // Squared, because the rise is faster after a shorter attack. The height of a note then
            // changes evenly while a sound that swells turns into a plucked one.
            self.level.fall(sustain, decay, (1.0 - pluck).powi(2));
        }
        end
    }

    /// Whether it has faded and will not come back. Without sustain it does so by itself.
    pub(crate) fn is_silent(&self) -> bool {
        let ends = match self.stage {
            Stage::Attack => false,
            Stage::Decay => self.shape.sustain <= 0.0,
            Stage::Release | Stage::GiveWay { .. } => true,
        };
        ends && self.level() < SILENT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Adsr = Adsr {
        attack: 0.5,
        decay: 1.0,
        sustain: 0.4,
        release: 2.0,
        pluck: 0.0,
    };

    fn seconds(envelope: &mut Envelope, seconds: f32) -> f32 {
        envelope.advance((seconds * SAMPLE_RATE as f32) as usize)
    }

    fn started(shape: Adsr) -> Envelope {
        let mut envelope = Envelope::default();
        assert!(envelope.is_silent());
        envelope.start(shape);
        envelope
    }

    #[test]
    fn follows_the_times_and_levels_of_its_shape() {
        let mut envelope = started(SHAPE);
        assert!(!envelope.is_silent());
        assert!(seconds(&mut envelope, 0.05) < 0.15, "a gentle start");
        let attacked = seconds(&mut envelope, 0.46);
        assert!((0.95..1.0).contains(&attacked), "{attacked}");
        let decayed = seconds(&mut envelope, 1.0);
        assert!((0.38..0.43).contains(&decayed), "{decayed}");
        assert!((seconds(&mut envelope, 60.0) - 0.4).abs() < 1e-6);

        envelope.release();
        let released = seconds(&mut envelope, 2.0);
        assert!((0.002..0.006).contains(&released), "{released}");
        assert!(!envelope.is_silent());
        assert!(seconds(&mut envelope, 4.0) <= 0.0);
        assert!(envelope.is_silent());
    }

    #[test]
    fn dividing_the_time_hardly_changes_a_pluck() {
        let level = |first: usize| {
            let mut envelope = started(Adsr {
                attack: 0.015,
                decay: 2.0,
                sustain: 0.0,
                release: 1.0,
                pluck: 0.0,
            });
            envelope.advance(first);
            for _ in 0..50 {
                envelope.advance(128);
            }
            envelope.advance(128 - first)
        };
        for first in (0..128).step_by(8) {
            let change = level(first) / level(0);
            assert!((change - 1.0).abs() < 0.01, "{first}: {change}");
        }
    }

    #[test]
    fn plucked_level_falls_from_the_end_of_its_attack() {
        // Every 10 ms for a second.
        let levels = |pluck: f32| -> Vec<_> {
            let mut envelope = started(Adsr {
                attack: 0.01,
                decay: 2.0,
                sustain: 0.0,
                release: 1.0,
                pluck,
            });
            (0..100).map(|_| seconds(&mut envelope, 0.01)).collect()
        };
        let plucked = levels(1.0);
        assert!((0.9..0.96).contains(&plucked[0]), "{}", plucked[0]);
        // The same share is lost in each of them: 99% in twice the time constants of a decay.
        for pair in plucked.windows(2) {
            let kept = pair[1] / pair[0];
            assert!((kept - (-0.0332_f32).exp()).abs() < 1e-3, "{kept}");
        }
        let highest = |levels: Vec<f32>| levels.into_iter().fold(0.0, f32::max);
        let [swelling, halfway] = [0.0, 0.5].map(|pluck| highest(levels(pluck)));
        println!("{swelling} {halfway}");
        assert!(swelling > 2.0 && (1.0..1.3).contains(&halfway));
    }

    #[test]
    fn falls_silent_by_itself_without_sustain() {
        let mut envelope = started(Adsr {
            sustain: 0.0,
            ..SHAPE
        });
        seconds(&mut envelope, 0.6);
        assert!(!envelope.is_silent());
        seconds(&mut envelope, 5.0);
        assert!(envelope.is_silent());
    }

    #[test]
    fn gives_way_quickly_to_a_tail_that_fades_as_usual() {
        let mut envelope = started(SHAPE);
        let held = seconds(&mut envelope, 5.0);
        envelope.give_way(0.1, 0.2);
        let tail = seconds(&mut envelope, 0.15) / held;
        assert!((0.12..0.17).contains(&tail), "{tail}");
        // 99% is lost in the 2 seconds of a release.
        let later = seconds(&mut envelope, 1.0) / held;
        assert!((later / tail - 0.1).abs() < 0.02, "{later} of {tail}");
        // One more note, and nothing is left.
        envelope.give_way(0.1, 0.2);
        assert!(seconds(&mut envelope, 0.3) < 1e-4);
        assert!(envelope.is_silent());
    }

    #[test]
    fn restarts_from_the_present_level() {
        let mut envelope = started(SHAPE);
        seconds(&mut envelope, 0.3);
        envelope.release();
        let before = envelope.advance(1);
        envelope.start(SHAPE);
        assert!((envelope.advance(1) - before).abs() < 1e-3);
    }
}
