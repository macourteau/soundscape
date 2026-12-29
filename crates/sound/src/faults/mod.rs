//! Looks for faults that a listener hears, in music that nobody thought of.
//!
//! A [`Scenario`](scenario::Scenario) is a piece of music with any valid controls. The real composer
//! and mixer play it, once as a whole and once for every element alone, and [`measure`] looks for the
//! kinds of fault that [`Kind`] lists. [`fuzz`] tries many scenarios.
//!
//! A [`Passage`](scenario::Passage) has notes that a test gives, for a fault that needs certain ones.
//!
//! The limits are between what was heard as a fault and what sounds right.

mod click;
mod drop;
mod fuzz;
mod mono;
mod overlap;
mod partials;
mod pumping;
mod regressions;
mod scenario;
mod tests;
mod trill;

use std::{
    fmt::{self, Display, Formatter},
    thread,
};

use drop::Drop;
use partials::{Tone, Tones};
use scenario::{Part, Stretch};
use soundscape_engine::{
    element::Element,
    harmony::{PitchClass, Tuning},
    instruments::InstrumentId,
    test_sound::{Recording, ear},
};

/// What can be wrong with a sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Kind {
    /// A tone trembles 4 to 24 times a second, in shares of its level up and down.
    Trill,
    /// The same in the whole mix, where it is harder to hear.
    MixTrill,
    /// A tone that rings on falls suddenly, because an echo or another note cancels it, in decibels.
    Cancelled,
    /// The same on both sides at once, because the reverb cancels it.
    CancelledInRoom,
    /// A tone falls suddenly without the end of a note, in decibels.
    Dropped,
    /// A note is much louder together with the end of the one before than either of them alone, in
    /// decibels.
    Overlap,
    /// The master pushes everything down quickly, in decibels.
    Pumping,
    /// A step or a bend within a sample, in multiples of the largest bends around it.
    Click,
    /// An element or an octave of it gets lost on one speaker, in decibels.
    OctaveLostInMono,
    /// A tone gets lost on one speaker, in decibels.
    ToneLostInMono,
    /// A tone that is steady on each side pulses on one speaker, in decibels.
    PulsesInMono,
}

impl Kind {
    /// The most that a listener accepts.
    const fn limit(self) -> f64 {
        match self {
            // A chord on warm analogue pads that was heard as trilling has 0.2 to 0.45, and one on
            // bowed metal 0.13 to 0.18. Without beating tones, pads and drones nearly always stay
            // below 0.05 and never pass 0.1.
            Self::Trill => 0.12,
            // Where these chords were heard, the mix trembles by 0.3 to 0.5. Half of all
            // pieces stay below 0.17.
            Self::MixTrill => 0.25,
            // The echo of a bell that was heard to break off takes 5 to 13 dB from its tones. Basses
            // with hardly any echo lose 1 dB.
            Self::Cancelled => 3.5,
            // The reverb comes back at any place in the cycle and at a different one on each side, as
            // in a room. In one ear it takes up to 15 dB for a third of a second, and seldom as much
            // from both: once more than 9 dB in 3,200 random pieces.
            // Tones that beat slowly fall by up to 10 dB in 0.1 seconds. The room takes as much.
            Self::Dropped | Self::CancelledInRoom => 11.0,
            // Two notes of the same strength have 3 dB more than one. Basses that were heard to
            // jump have 2.3 to 5 dB. The master with every element at its maximum, which was heard
            // as ducking, takes 1.6 to 4 dB at once, and in the built-in scenes nothing.
            Self::Overlap | Self::Pumping => 2.0,
            // Noise and the edges of a saw wave stay below 2.
            Self::Click => 4.0,
            // Two sides that have nothing to do with each other lose 3 dB on average. The longer
            // and the wider the sound, the closer it is to that: octaves reach 6 dB by chance and
            // tones 10 dB, while a side that is upside down costs 15 dB and more.
            Self::OctaveLostInMono => 7.0,
            Self::ToneLostInMono => 12.0,
            // By chance 10.5 dB. Sides that drift apart by half a cycle a second have 24.
            Self::PulsesInMono => 14.0,
        }
    }
}

/// One measurement, which is a fault above the limit of its kind.
#[derive(Debug, Clone, Copy)]
struct Finding {
    kind: Kind,
    /// Where it was heard. None is the whole mix.
    element: Option<Element>,
    instrument: Option<InstrumentId>,
    /// Seconds from the start of the stretch.
    at: f64,
    /// Its frequency, unless it has none.
    hertz: Option<f64>,
    /// How many times a second a tone trembles.
    rate: Option<f64>,
    /// How much, in the unit of the kind.
    amount: f64,
}

impl Finding {
    fn is_fault(&self) -> bool {
        self.amount > self.kind.limit()
    }

    /// Whether it is of the same kind in the same instrument.
    fn is_like(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.element == other.element
            && self.instrument == other.instrument
    }
}

impl Display for Finding {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self {
            kind, at, amount, ..
        } = self;
        write!(
            f,
            "{kind:?} {amount:.2} (limit {}) at {at:.2} s",
            kind.limit()
        )?;
        if let Some(hertz) = self.hertz {
            write!(f, ", {hertz:.1} Hz")?;
        }
        if let Some(rate) = self.rate {
            write!(f, ", {rate:.1} times a second")?;
        }
        match (self.element, self.instrument) {
            (Some(element), Some(instrument)) => write!(f, ", {element:?} ({instrument:?})"),
            (Some(element), None) => write!(f, ", {element:?}"),
            _ => write!(f, ", the whole mix"),
        }
    }
}

/// Tones of one window that are followed.
const TONES: usize = 8;

/// The share of the loudest tone that another one needs to count, as amplitude for an ear: 20 dB
/// below it. Others are covered.
const COVERED: f64 = 0.1;

/// The same in the whole mix: 12 dB below it. More is going on there.
const COVERED_IN_MIX: f64 = 0.25;

/// The same for one element against the loudest tone of the whole mix: 40 dB below it. An element that only fades out
/// in a stretch has nothing louder of its own.
const SILENT: f64 = 0.01;

/// Everything that is measured, faults or not. Kinds that look at tones have a finding for every
/// tone and every 1.4 seconds.
fn measure(stretch: &Stretch) -> Vec<Finding> {
    let whole = Place {
        stretch,
        element: None,
    };
    let tones = Tones::new(&stretch.mix).find(TONES);
    let silent = SILENT * loudest(&tones);
    let measure_part = |part: &Part| {
        let element = Some(part.element);
        Place { stretch, element }.measure_part(part, silent)
    };
    thread::scope(|scope| {
        let parts: Vec<_> = stretch
            .parts
            .iter()
            .map(|part| scope.spawn(move || measure_part(part)))
            .collect();
        let mut findings = whole.measure_whole(&tones);
        for part in parts {
            findings.extend(part.join().expect("a part is measured"));
        }
        findings
    })
}

/// The faults in a stretch, only the strongest of every kind in every instrument, strongest first.
fn faults(stretch: &Stretch) -> Vec<Finding> {
    let mut faults: Vec<_> = measure(stretch)
        .into_iter()
        .filter(Finding::is_fault)
        .collect();
    let excess = |fault: &Finding| fault.amount / fault.kind.limit();
    faults.sort_by(|a, b| excess(b).total_cmp(&excess(a)));
    let mut strongest: Vec<Finding> = Vec::new();
    for fault in faults {
        if !strongest.iter().any(|other| other.is_like(&fault)) {
            strongest.push(fault);
        }
    }
    strongest
}

/// A part of a stretch in which faults are looked for.
#[derive(Clone, Copy)]
struct Place<'a> {
    stretch: &'a Stretch,
    /// None is the whole mix.
    element: Option<Element>,
}

impl Place<'_> {
    fn finding(self, kind: Kind, at: f64, hertz: Option<f64>, amount: f64) -> Finding {
        let element = self.element;
        Finding {
            kind,
            element,
            instrument: element.and_then(|element| self.stretch.instrument(element, at)),
            at,
            hertz,
            rate: None,
            amount,
        }
    }

    fn measure_whole(self, tones: &[Vec<Tone>]) -> Vec<Finding> {
        let Stretch { mix, output, .. } = self.stretch;
        let duck = pumping::duck(mix, output);
        let mut findings = vec![
            self.finding(Kind::Pumping, duck.at, None, duck.depth),
            self.click(output),
        ];
        // Noise of one element around a tone of another does not make it tremble for an ear, which
        // hears two things. Two tones do.
        findings.extend(self.trills(tones, COVERED_IN_MIX * loudest(tones), |tone| {
            tone.lines > 0.8
        }));
        findings
    }

    fn measure_part(self, part: &Part, silent: f64) -> Vec<Finding> {
        let mut findings = vec![self.click(&part.dry)];
        if let Some(halves) = &part.halves {
            let onsets = self.stretch.onsets(part.element);
            for &(at, pitch) in &onsets {
                let mut later = onsets.iter().map(|&(later, _)| later);
                let next = later.find(|&later| later > at).unwrap_or(f64::MAX);
                if let Some(overlap) = overlap::overlap(&part.dry, halves, at, next) {
                    let hertz = Tuning::EQUAL.frequency(pitch, PitchClass::C);
                    // Whatever a slow swell consists of, it is not a jump.
                    let amount = overlap.excess.min(overlap.rise - 1.0);
                    findings.push(self.finding(Kind::Overlap, at, Some(hertz), amount));
                }
            }
        }
        for (hertz, loss) in mono::lost_octaves(&part.heard) {
            findings.push(self.finding(Kind::OctaveLostInMono, 0.0, hertz, loss));
        }
        // Drums and noise have no tones that last.
        if matches!(part.element, Element::Percussion | Element::Noise) {
            return findings;
        }
        let tones = Tones::new(&part.heard).find(TONES);
        let floor = silent.max(COVERED * loudest(&tones));
        findings.extend(self.trills(&tones, floor, |tone| tone.purity > 0.3));
        findings.extend(self.drops(part, &tones, floor));
        for folded in mono::folded(&tones) {
            let of_kind = |kind, amount| self.finding(kind, folded.at, Some(folded.hertz), amount);
            let loss = folded.loss.map(|loss| of_kind(Kind::ToneLostInMono, loss));
            let pulse = folded.pulse.map(|pulse| of_kind(Kind::PulsesInMono, pulse));
            findings.extend(loss.into_iter().chain(pulse));
        }
        findings
    }

    fn click(self, heard: &Recording) -> Finding {
        let click = click::click(heard);
        self.finding(Kind::Click, click.at, None, click.contrast.into())
    }

    fn trills(
        self,
        tones: &[Vec<Tone>],
        floor: f64,
        is_tone: impl Fn(&Tone) -> bool,
    ) -> Vec<Finding> {
        let kind = if self.element.is_some() {
            Kind::Trill
        } else {
            Kind::MixTrill
        };
        let tones = tones.iter().flatten().filter(|tone| is_tone(tone));
        let findings = tones.filter_map(|tone| {
            let tremor = trill::tremor(tone.hertz, &tone.stereo(), floor / ear(tone.hertz))?;
            // Breath around a tone is meant to waver. How deeply follows from how strong it is. The
            // tones of tuned noise are noise themselves. In a band that goes on beyond what is heard
            // as one tone, they are breath too. In a narrow one they are faulty. Its strength is taken
            // from what was measured, so it is compared with that.
            let breath = match self.element {
                Some(Element::TunedNoise) => tone.beyond,
                _ => 1.0 - tone.lines,
            };
            let breath = (breath.max(0.0) / (1.0 - breath).max(1e-9)).sqrt();
            let depth = if tremor.measured > breath {
                tremor.depth
            } else {
                0.0
            };
            let at = tone.start + tremor.at;
            Some(Finding {
                rate: Some(tremor.rate),
                ..self.finding(kind, at, Some(tone.hertz), depth)
            })
        });
        findings.collect()
    }

    fn drops(self, part: &Part, tones: &[Vec<Tone>], floor: f64) -> Vec<Finding> {
        let mut findings = Vec::new();
        let dry = Tones::new(&part.dry);
        let echoed = Tones::new(&part.echoed);
        // The notes of others do not ring out, and they have no echoes.
        let rings = matches!(
            part.element,
            Element::Bells | Element::Leads | Element::Bass
        );
        for tone in tones.iter().flatten().filter(|tone| tone.lines > 0.8) {
            let floor = floor / ear(tone.hertz);
            let source = dry.again(tone);
            let of_kind = |kind, drop: Drop| {
                self.finding(kind, tone.start + drop.at, Some(tone.hertz), drop.depth)
            };
            if rings {
                let echoed = echoed.again(tone);
                for (levels, source) in echoed.ways().iter().zip(source.ways()) {
                    let drop = drop::drop_beside(levels, &source, floor);
                    findings.extend(drop.map(|drop| of_kind(Kind::Cancelled, drop)));
                }
                let drop = drop::drop_beside(&tone.stereo(), &echoed.stereo(), floor);
                findings.extend(drop.map(|drop| of_kind(Kind::CancelledInRoom, drop)));
            }
            if let Some(drop) = drop::drop(&source.stereo(), floor)
                && !self.stretch.has_change(part.element, tone.start + drop.at)
            {
                findings.push(of_kind(Kind::Dropped, drop));
            }
        }
        findings
    }
}

/// The level of the loudest of these tones, for an ear.
fn loudest(tones: &[Vec<Tone>]) -> f64 {
    let level = |tone: &Tone| ear(tone.hertz) * partials::mean(&tone.stereo());
    tones.iter().flatten().map(level).fold(0.0, f64::max)
}
