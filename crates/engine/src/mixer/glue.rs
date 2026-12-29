//! Holds the mix together: one gain for many buses, which follows their sum.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use super::routing::{BusId, PerBus};
use crate::{
    audio::{BLOCK, Gain, Rate, SAMPLE_RATE, StereoBlock, flush},
    dsp::{FLAT, StateVariable},
    effects::{Compressor, CompressorSettings, mean_square},
};

/// How a glue is set.
#[derive(Debug, Clone, Copy)]
pub(super) struct GlueSettings {
    /// The buses that are measured and that get the gain. Only those that lead to the master count.
    pub(super) members: fn(BusId) -> bool,
    /// What lies below this, in hertz, is not measured, so that the bass does not conduct the rest.
    pub(super) low_cut: f32,
    /// Seconds over which the usual level is a mean.
    pub(super) memory: f32,
    /// The threshold is in decibels against the usual level. The make-up is the mean reduction, so
    /// that the loudness stays.
    pub(super) compressor: CompressorSettings,
}

/// A sound this much weaker than the usual level, as a share of its power, is a pause: 20 dB.
const PAUSE: f32 = 0.01;

/// How much more a block counts than the mean of all before it while the memory of a bus fills. Music
/// opens with a swell, and so does an element that is switched on. A plain mean would lag behind it,
/// and the gain would dip by up to 2 dB.
const OPENING: f32 = 3.0;

/// The compressor of the whole mix, or of a part of it.
///
/// Every member gets the same gain, computed from their sum. The members then add up to what a bus
/// for all of them would give, and each one still has a stem of its own.
///
/// The threshold follows the usual level of the sum, so the mean reduction is the same however loud
/// the listener wants the music. That level is not measured behind the levels of the buses, where
/// it would take its time to notice that a slider has moved. It is computed: from the usual power
/// of every bus before its level, and the level as it is. A slider therefore moves the threshold
/// at once.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Glue {
    compressor: Compressor,
    low_cut: StateVariable,
    /// The share of a usual power that a block replaces once the memory is full.
    share: f32,
    members: PerBus<Option<Member>>,
}

/// What the glue knows of one bus, all of it before the level of the bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Member {
    lows: Lows,
    /// The power of this block without the lows. The filter is late, so it can be below 0; only its
    /// mean is right.
    power: f32,
    /// The mean power over the memory.
    usual: f32,
    /// Blocks remembered since its level was last 0. It stops at its limit, long after the memory is
    /// full.
    remembered: u16,
}

impl Glue {
    /// `leads_to_master` says whether the output of a bus is a part of the mix.
    pub(super) fn new(
        settings: &GlueSettings,
        leads_to_master: impl Fn(BusId) -> bool,
        rate: Rate,
    ) -> Self {
        let member = |id| {
            let is_member = (settings.members)(id) && leads_to_master(id);
            is_member.then(|| Member {
                lows: Lows::new(settings.low_cut),
                power: 0.0,
                usual: 0.0,
                remembered: 0,
            })
        };
        Self {
            compressor: Compressor::settled(settings.compressor),
            low_cut: StateVariable::new(settings.low_cut, FLAT, rate),
            share: BLOCK as f32 / (settings.memory * SAMPLE_RATE as f32),
            members: PerBus::from_fn(member),
        }
    }

    /// Whether a bus gets the gain.
    pub(super) fn holds(&self, id: BusId) -> bool {
        self.members[id].is_some()
    }

    /// Measures what a bus plays in this block, before its level.
    pub(super) fn measure(&mut self, id: BusId, sound: &StereoBlock) {
        if let Some(member) = &mut self.members[id] {
            member.power = mean_square(sound) - member.lows.power(sound);
        }
    }

    /// The gain of all members for this block. `sum` is what they add up to behind their levels,
    /// and is used up.
    pub(super) fn gain(&mut self, mut sum: StereoBlock, levels: &PerBus<Gain>) -> Gain {
        for (left, right) in sum.left.iter_mut().zip(&mut sum.right) {
            [*left, *right] = self.low_cut.high([*left, *right]);
        }
        self.low_cut.flush();
        let power = mean_square(&sum);
        // Silence has a level too, far below every threshold.
        let above = |usual: f32| 10.0 * ((power + 1e-12) / (usual + 1e-12)).log10();
        let usual = self.usual(levels);
        // Otherwise the first note after a pause would meet a threshold that is far too low.
        if power <= PAUSE * usual {
            return self.compressor.gain_in_pause(above(usual));
        }
        self.remember(levels);
        self.compressor.next_gain(above(self.usual(levels)))
    }

    #[cfg(test)]
    pub(super) const fn reduction(&self) -> f32 {
        self.compressor.reduction()
    }

    /// The power to expect from the members at these levels.
    fn usual(&self, levels: &PerBus<Gain>) -> f32 {
        let powers = BusId::all().filter_map(|id| {
            let member = self.members[id].as_ref()?;
            Some(member.usual.max(0.0) * levels[id].to * levels[id].to)
        });
        powers.sum()
    }

    /// Moves the usual power of every bus on by this block.
    ///
    /// An element at 0 plays nothing, so its bus says nothing about how loud it will be. When the
    /// level rises again, its memory fills as at the start of the music. It counts from that moment
    /// and not from the first note, so the pauses of an element whose notes are rare belong to it.
    fn remember(&mut self, levels: &PerBus<Gain>) {
        for id in BusId::all() {
            if let Some(member) = &mut self.members[id] {
                member.remembered = if levels[id].to > 0.0 {
                    member.remembered.saturating_add(1)
                } else {
                    0
                };
                let share = (OPENING / f32::from(member.remembered)).clamp(self.share, 1.0);
                member.usual = flush(member.usual + (member.power - member.usual) * share);
            }
        }
    }
}

/// Measures the lows of a bus, at a low rate because there is one for every bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Lows(StateVariable);

impl Lows {
    /// Frames in a block.
    const FRAMES: usize = 8;

    /// What lies below a cutoff in hertz, up to a few hundred.
    fn new(cutoff: f32) -> Self {
        let frame = BLOCK as f64 / Self::FRAMES as f64 / f64::from(SAMPLE_RATE);
        let warped = (PI * f64::from(cutoff) * frame).tan();
        Self(StateVariable::from_prototype(warped, 1.0 / f64::from(FLAT)))
    }

    /// The mean square of the lows of both channels in this block. Over time, this and the power
    /// of what a high-pass of the same cutoff keeps add up to the whole.
    fn power(&mut self, sound: &StereoBlock) -> f32 {
        let mut power = 0.0;
        for frame in 0..Self::FRAMES {
            let means = [&sound.left, &sound.right].map(|side| {
                let [start, end] = [frame, frame + 1].map(|at| at * side.len() / Self::FRAMES);
                let mean = side[start..end].iter().sum::<f32>() / (end - start) as f32;
                f64::from(mean)
            });
            let [_, low] = self.0.step(means);
            power += low.iter().map(|low| low * low).sum::<f64>();
        }
        self.0.flush();
        (power / (2 * Self::FRAMES) as f64) as f32
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::{
        super::{
            level::{Smooth, room},
            wiring::WIRING,
        },
        *,
    };
    use crate::{
        Engine,
        element::{Element, PerElement},
        scenes::{Amount, ControlChange, Controls, LevelRange, Scene},
        test_sound::{Recording, each, scaled, sine, spectrum},
        time::SampleTime,
    };

    const SECOND: usize = SAMPLE_RATE as usize / BLOCK;

    fn settings() -> GlueSettings {
        WIRING.glue.expect("the mix is glued")
    }

    fn level_range(low: u16, high: u16) -> LevelRange {
        let [low, high] = [low, high].map(|l| Amount::try_from(l).expect("a valid amount"));
        LevelRange::new(low, high).expect("a valid range")
    }

    /// The controls with every level this many times as high, as far as the sliders go.
    fn louder(mut controls: Controls, times: f32) -> Controls {
        for element in Element::ALL {
            let range = controls.levels[element];
            let [low, high] = [range.low(), range.high()]
                .map(|level| (f32::from(level.thousandths()) * times).min(1000.0) as u16);
            controls.levels[element] = level_range(low, high);
        }
        controls
    }

    /// The reduction in decibels after every block of the next seconds.
    fn reductions(engine: &mut Engine, seconds: usize) -> Vec<f32> {
        let blocks = 0..seconds * SECOND;
        let reductions = blocks.map(|_| {
            engine.render();
            engine.mixer().glue_reduction()
        });
        reductions.collect()
    }

    fn mean(values: &[f32]) -> f32 {
        values.iter().sum::<f32>() / values.len() as f32
    }

    /// The mean of every stretch of some seconds, which overlap.
    fn averages(values: &[f32], seconds: usize) -> Vec<f32> {
        let stretches = values.windows(seconds * SECOND).step_by(SECOND / 10);
        stretches.map(mean).collect()
    }

    fn range(values: &[f32]) -> [f32; 2] {
        [f32::min, f32::max].map(|choose| values.iter().copied().reduce(choose).expect("some"))
    }

    /// How far the values swing at some rates per second, as a root mean square.
    fn swing(values: &[f32], from: f64, to: f64) -> f64 {
        let length = 1 << values.len().ilog2();
        let powers = spectrum(&values[values.len() - length..]);
        let bin = |hertz: f64| (hertz * length as f64 / SECOND as f64) as usize;
        let sum: f64 = powers[bin(from)..bin(to)].iter().sum();
        // The window has a mean square of 1.5, and the other half of the bins mirrors this one.
        (2.0 * sum / 1.5).sqrt() / length as f64
    }

    /// The glue takes 2 to 3 dB on average in these scenes, however loud they are.
    fn check_mean_reduction(scenes: &[Scene]) {
        const LENGTH: usize = 180;
        each(scenes.iter().copied(), |scene| {
            let controls = scene.controls();
            let mean_at = |controls| {
                let heard = reductions(&mut Engine::new(1, controls), LENGTH);
                mean(&heard[20 * SECOND..])
            };
            let usual = mean_at(controls);
            // 12 dB down, and 9 dB up as far as the sliders go.
            let [quiet, loud] = [0.5, 1.68].map(|times| mean_at(louder(controls, times)));
            let loudest = mean_at(louder(controls, 1000.0));
            println!("{scene:?}: {usual:.2} dB, {quiet:.2}, {loud:.2}, at the most {loudest:.2}");
            for reduction in [usual, quiet, loud, loudest] {
                assert!((2.0..3.0).contains(&reduction), "{scene:?}: {reduction}");
            }
            for other in [quiet, loud] {
                assert!((other - usual).abs() < 0.3, "{scene:?}: {other}, {usual}");
            }
        });
    }

    #[test]
    fn mean_reduction_is_2_to_3_db_however_loud_the_music_is() {
        // One with much bass, and one with a beat.
        check_mean_reduction(&[Scene::Deep, Scene::Pulse]);
    }

    #[test]
    #[ignore = "computes 72 minutes of music, for when the glue changes"]
    fn mean_reduction_is_2_to_3_db_in_every_scene_however_loud() {
        check_mean_reduction(&Scene::ALL);
    }

    #[test]
    fn loudness_stays_and_the_gain_does_not_flutter() {
        const LENGTH: usize = 120;
        each(Scene::ALL, |scene| {
            let mut glued = Engine::new(1, scene.controls());
            let mut plain = glued.clone().without_glue();
            let mut heard = [(); 2].map(|()| Recording::default());
            let mut reductions = Vec::new();
            for block in 0..LENGTH * SECOND {
                for (heard, engine) in heard.iter_mut().zip([&mut glued, &mut plain]) {
                    let output = engine.render();
                    if block >= 20 * SECOND {
                        heard.left.extend(&output.left);
                        heard.right.extend(&output.right);
                    }
                }
                reductions.push(glued.mixer().glue_reduction());
            }
            let louder = heard[0].loudness() - heard[1].loudness();
            let slow = swing(&reductions, 2.0, 8.0);
            let quick = swing(&reductions, 4.0, 16.0);
            println!("{scene:?}: {louder:+.2} LU, {slow:.3} dB at 2-8 Hz, {quick:.3} at 4-16 Hz");
            assert!(louder.abs() < 0.5, "{scene:?}: {louder}");
            assert!(slow.max(quick) < 0.3, "{scene:?}: {slow} {quick}");
        });
    }

    /// Turning an element down in its scene hardly changes what the glue does to the others.
    fn check_sliders(cases: impl IntoIterator<Item = (Scene, Element)>) {
        const START: usize = 60;
        const LENGTH: usize = 30;
        let all = std::sync::Mutex::new(Vec::new());
        each(cases, |(scene, element)| {
            let mut engine = Engine::new(1, scene.controls());
            reductions(&mut engine, START);
            let mut other = engine.clone();
            // The composer still counts it as switched on, so all notes stay the same.
            let off = ControlChange::Level {
                element,
                range: level_range(1, 1),
            };
            other.apply(off).expect("a valid change");
            let [with, without] = [&mut engine, &mut other].map(|e| reductions(e, LENGTH));
            let rise: Vec<_> = with.iter().zip(without).map(|(a, b)| a - b).collect();
            let rise = averages(&rise, 3);
            let [least, most] = range(&rise);
            println!("{scene:?} without {element:?}: {least:+.2} to {most:+.2} dB");
            assert!(least > -2.0 && most < 2.0, "{scene:?}, {element:?}");
            all.lock().expect("no panic").extend(rise);
        });
        let all = all.into_inner().expect("no panic");
        let within = all.iter().filter(|rise| rise.abs() <= 1.0).count();
        let share = within as f32 / all.len() as f32;
        println!("within 1 dB: {share:.3} of the time");
        assert!(share > 0.95, "{share}");
    }

    #[test]
    fn a_slider_hardly_moves_the_other_elements() {
        // Those that are most of their scene.
        check_sliders([
            (Scene::Deep, Element::Bass),
            (Scene::Pulse, Element::Percussion),
            (Scene::Still, Element::Pads),
        ]);
    }

    #[test]
    #[ignore = "computes more than an hour of music, for when the glue changes"]
    fn no_slider_moves_the_other_elements_in_any_scene() {
        check_sliders(Scene::ALL.into_iter().flat_map(|scene| {
            let playing = move |element: &Element| {
                let is_member = (settings().members)(BusId::Element(*element));
                is_member && scene.controls().levels[*element].high().thousandths() > 0
            };
            let elements = Element::ALL.into_iter().filter(playing);
            elements.map(move |element| (scene, element))
        }));
    }

    /// While an element is at 0, its bus plays nothing, and nothing is known of how loud it will be.
    #[test]
    fn elements_that_are_switched_on_are_reduced_as_usual_at_once() {
        const BEFORE: usize = 60;
        const AFTER: usize = 120;
        let some: &[Element] = &[Element::Drone, Element::Pads];
        let cases = Scene::ALL.map(|scene| [(scene, some), (scene, &Element::ALL)]);
        each(cases.into_iter().flatten(), |(scene, switched_on)| {
            let mut controls = scene.controls();
            let levels = controls.levels;
            for (element, range) in controls.levels.iter_mut() {
                if element != Element::Noise {
                    *range = level_range(0, 0);
                }
            }
            let mut engine = Engine::new(1, controls);
            reductions(&mut engine, BEFORE);
            for &element in switched_on {
                let range = levels[element];
                let on = ControlChange::Level { element, range };
                engine.apply(on).expect("a valid change");
            }
            let heard = reductions(&mut engine, 2);
            let after = reductions(&mut engine, AFTER);

            let usual = mean(&after[AFTER / 2 * SECOND..]);
            let first = mean(&[&heard[..], &after[..3 * SECOND]].concat()) - usual;
            let [least, most] = range(&averages(&after[..18 * SECOND], 3)).map(|r| r - usual);
            println!(
                "{scene:?}, {} on: {usual:.2} dB, {first:+.2} in the first 5 s, then {least:+.2} \
                 to {most:+.2}",
                switched_on.len()
            );
            assert!(first.abs() < 1.0, "{scene:?}: {first:+}");
            assert!(least > -1.0 && most < 1.0, "{scene:?}: {least:+} {most:+}");
        });
    }

    /// Where one slider moves the gain that makes room the most: seven elements take up all that fits,
    /// and the last one comes in at its maximum.
    fn check_both_gains(scenes: &[Scene]) {
        const LENGTH: usize = 40;
        const FITTING: u16 = 730;
        let cases = scenes.iter();
        let cases = cases.flat_map(|&scene| Element::ALL.map(|element| (scene, element)));
        each(cases, |(scene, element)| {
            let mut controls = scene.controls();
            controls.levels = PerElement::from_fn(|_| level_range(FITTING, FITTING));
            controls.levels[element] = level_range(0, 0);
            let mut without = Engine::new(2, controls);
            reductions(&mut without, 60);
            let before = decibels(room(&controls.levels));
            let mut with = without.clone();
            controls.levels[element] = level_range(1000, 1000);
            let up = ControlChange::Level {
                element,
                range: controls.levels[element],
            };
            with.apply(up).expect("a valid change");
            let making_room = decibels(room(&controls.levels)) - before;

            let [without, with] = [&mut without, &mut with].map(|e| reductions(e, LENGTH));
            let moved = without.iter().zip(&with);
            let moved: Vec<_> = moved.map(|(a, b)| making_room + a - b).collect();
            let usual = mean(&moved);
            let [least, most] = range(&averages(&moved, 3));
            println!("{scene:?}, {element:?}: {usual:+.2} dB, for 3 s {least:+.2} to {most:+.2}");
            assert!(
                (-1.8..0.0).contains(&usual),
                "{scene:?}, {element:?}: {usual}"
            );
            assert!(
                least > -2.5 && most < 0.5,
                "{scene:?}, {element:?}: {least} {most}"
            );
        });
    }

    #[test]
    fn one_slider_moves_the_others_little_through_both_gains() {
        check_both_gains(&[Scene::Everyday]);
    }

    #[test]
    #[ignore = "computes an hour of music, for when a gain on the mix changes"]
    fn one_slider_moves_the_others_little_in_other_scenes_as_well() {
        check_both_gains(&[Scene::Glass, Scene::Cover]);
    }

    #[test]
    fn music_opens_without_a_swell_or_a_dip() {
        let make_up = settings().compressor.make_up;
        each(Scene::ALL, |scene| {
            let mut engine = Engine::new(1, scene.controls());
            // It opens, and it goes on from silence as the file of a finished piece does.
            for case in ["start", "from silence"] {
                let gains: Vec<_> = reductions(&mut engine, 20)
                    .iter()
                    .map(|reduction| make_up - reduction)
                    .collect();
                assert!(gains[0].abs() < 0.3, "{scene:?}, {case}: {}", gains[0]);
                let [least, most] = range(&averages(&gains, 3));
                println!("{scene:?}, {case}: gain {least:+.2} to {most:+.2} dB");
                assert!(least > -1.5 && most < 1.5, "{scene:?}, {case}");
                engine = engine.from_silence();
            }
        });
    }

    /// A glue on its own, fed with a tone in the bus of the pads.
    #[derive(Clone)]
    struct Bench {
        glue: Glue,
        level: Smooth,
        rate: Rate,
        blocks: u64,
    }

    impl Bench {
        fn new(rate: Rate) -> Self {
            Self {
                glue: Glue::new(&settings(), |_| true, rate),
                level: Smooth::new(1.0),
                rate,
                blocks: 0,
            }
        }

        /// Plays some seconds at a power in decibels while the level glides to a value, and returns
        /// the gains.
        fn play(&mut self, seconds: f32, decibels: f32, level: f32) -> Vec<Gain> {
            let pads = BusId::Element(Element::Pads);
            let size = 10.0_f32.powf(decibels / 20.0) * 2.0_f32.sqrt();
            let blocks = (seconds * SECOND as f32) as usize;
            let gains = (0..blocks).map(|_| {
                let start = SampleTime(self.blocks * BLOCK as u64);
                self.blocks += 1;
                let mut sound = StereoBlock::SILENCE;
                sound.silence(self.rate.block(start));
                for (sample, left) in (self.rate.sample(start)..).zip(&mut *sound.left) {
                    let cycles = 750.0 * sample as f64 / f64::from(self.rate.hertz());
                    *left = size * (2.0 * PI * cycles.fract()).sin() as f32;
                }
                sound.right.copy_from_slice(&sound.left);
                self.glue.measure(pads, &sound);
                let level = self.level.towards(level);
                sound.scale(level);
                self.glue.gain(sound, &PerBus::all(level))
            });
            gains.collect()
        }

        /// Strokes, rests and moves of the level.
        fn play_varied(&mut self) -> Vec<Gain> {
            let mut gains = self.play(10.0, -30.0, 0.5);
            for (seconds, decibels, level) in [
                (0.1, -15.0, 0.5),
                (2.0, -33.0, 0.5),
                (3.0, -33.0, 1.0),
                (5.0, -200.0, 1.0),
                (0.3, -20.0, 0.1),
                (4.0, -28.0, 0.1),
            ] {
                gains.extend(self.play(seconds, decibels, level));
            }
            gains
        }
    }

    fn decibels(gain: f32) -> f32 {
        20.0 * gain.log10()
    }

    #[test]
    fn gain_has_no_steps() {
        let mut before = 1.0_f32;
        for gain in Bench::new(Rate::CLOCK).play_varied() {
            assert_eq!(gain.from.to_bits(), before.to_bits());
            let change = decibels(gain.to / gain.from);
            assert!(change.abs() < 0.5, "{change} dB within a block");
            before = gain.to;
        }
    }

    #[test]
    fn gain_is_the_same_at_every_rate() {
        let usual = Bench::new(Rate::CLOCK).play_varied();
        for hertz in [Rate::LOWEST, 11_111, 44_100, 96_000, Rate::HIGHEST] {
            let rate = Rate::new(hertz).expect("a rate in the range");
            let gains = Bench::new(rate).play_varied();
            let wrong = gains.iter().zip(&usual);
            let wrong = wrong.map(|(gain, usual)| decibels(gain.to / usual.to).abs());
            let most = wrong.fold(0.0, f32::max);
            println!("{hertz} Hz: up to {most:.3} dB");
            assert!(most < 0.1, "{hertz}: {most}");
        }
    }

    #[test]
    fn deep_strokes_do_not_conduct_the_rest() {
        let [pads, bass] = [Element::Pads, Element::Bass].map(BusId::Element);
        let mut glue = Glue::new(&settings(), |_| true, Rate::CLOCK);
        let level = PerBus::all(Gain::constant(1.0));
        // A steady chord, and twice a second a stroke of the bass that is twice as strong.
        let sounds = scaled(sine(750.0, 30.0), 0.05).zip(sine(45.0, 30.0));
        let size = |block: usize| {
            let turns = 2.0 * block as f32 / SECOND as f32;
            0.1 * (0.5 - 0.5 * (TAU * turns).cos()).powi(2)
        };
        let gains = sounds.enumerate().map(|(block, (chord, mut stroke))| {
            stroke.scale(Gain {
                from: size(block),
                to: size(block + 1),
            });
            glue.measure(pads, &chord);
            glue.measure(bass, &stroke);
            let mut sum = chord;
            sum.add(&stroke, Gain::constant(1.0));
            decibels(glue.gain(sum, &level).to)
        });
        let gains: Vec<_> = gains.collect();
        let [least, most] = range(&gains[20 * SECOND..]);
        println!("gain {least:+.2} to {most:+.2} dB");
        assert!(most - least < 0.5, "{least} {most}");
    }

    #[test]
    fn moving_every_level_moves_the_threshold_along() {
        let mut bench = Bench::new(Rate::CLOCK);
        let before = bench.play(60.0, -30.0, 1.0);
        let usual = decibels(before[before.len() - 1].to);
        for level in [0.25, 1.0, 0.001, 2.8] {
            for gain in bench.play(5.0, -30.0, level) {
                let change = decibels(gain.to) - usual;
                assert!(change.abs() < 0.2, "at {level}: {change}");
            }
        }
    }

    #[test]
    fn a_note_after_a_long_pause_is_treated_as_if_there_had_been_none() {
        let mut played = Bench::new(Rate::CLOCK);
        played.play(60.0, -30.0, 1.0);
        let mut rested = played.clone();
        rested.play(120.0, -200.0, 1.0);
        let note = |bench: &mut Bench| bench.play(3.0, -26.0, 1.0);
        let [before, after] = [&mut played, &mut rested].map(note);
        for (block, (before, after)) in before.iter().zip(&after).enumerate() {
            let change = decibels(after.to / before.to);
            assert!(change.abs() < 0.3, "{block}: {change}");
        }
    }

    #[test]
    fn every_member_gets_the_same_gain_and_nothing_else_does() {
        let mut glued = Engine::new(1, Scene::Pulse.controls());
        reductions(&mut glued, 30);
        let mut plain = glued.clone().without_glue();
        let mut heard = 0;
        let mut before = glued.mixer().glue_reduction();
        for _ in 0..5 * SECOND {
            glued.render();
            plain.render();
            let after = glued.mixer().glue_reduction();
            let make_up = settings().compressor.make_up;
            let [from, to] = [before, after].map(|r| 10.0_f32.powf((make_up - r) / 20.0));
            before = after;
            let mut sum = StereoBlock::SILENCE;
            for id in glued.stems() {
                let mut expected = plain.stem(id).clone();
                if (settings().members)(id) {
                    expected.scale(Gain { from, to });
                }
                let stem = glued.stem(id);
                for (a, b) in stem.left.iter().zip(&expected.left) {
                    assert!((a - b).abs() < 1e-6, "{id:?}: {a} {b}");
                }
                heard += usize::from(stem.peak() > 1e-4);
                sum.add(stem, Gain::constant(1.0));
            }
            for (a, b) in sum.right.iter().zip(&glued.mix().right) {
                assert!((a - b).abs() < 1e-6, "{a} {b}");
            }
        }
        assert!(heard > 5 * 5 * SECOND, "five stems at a time: {heard}");
    }

    #[test]
    fn lows_and_the_rest_add_up_to_the_whole() {
        // Between them, the filters must neither lose nor count anything twice, or the bass would
        // move the threshold away from what is measured.
        for hertz in [40.0, 100.0, 250.0, 3_000.0] {
            let mut lows = Lows::new(100.0);
            let mut cut = StateVariable::new(100.0, FLAT, Rate::CLOCK);
            let (mut computed, mut measured) = (0.0, 0.0);
            for mut block in sine(hertz, 4.0) {
                computed += mean_square(&block) - lows.power(&block);
                for (left, right) in block.left.iter_mut().zip(&mut block.right) {
                    [*left, *right] = cut.high([*left, *right]);
                }
                measured += mean_square(&block);
            }
            let wrong = 10.0 * (computed / measured).log10();
            assert!(wrong.abs() < 0.2, "{hertz} Hz: {wrong} dB");
        }
    }
}
