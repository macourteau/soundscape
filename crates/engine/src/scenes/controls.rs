use serde::{Deserialize, Serialize};

use super::Course;
use crate::{
    element::{Element, PerElement},
    harmony::{Mode, PitchClass},
    instruments::InstrumentSet,
    time::Tempo,
};

/// A setting from 0 to 1, in whole thousandths.
///
/// Whole numbers keep musical decisions identical on every processor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(try_from = "u16")]
pub struct Amount(u16);

impl Amount {
    pub(super) const MAX: u16 = 1000;

    pub(super) const fn permille(value: u16) -> Self {
        assert!(value <= Self::MAX);
        Self(value)
    }

    /// The amount in thousandths, for musical decisions.
    #[must_use]
    pub const fn thousandths(self) -> u16 {
        self.0
    }

    /// The amount on the way from this one to another, after some thousandths of it.
    fn towards(self, to: Self, progress: u32) -> Self {
        let max = u32::from(Self::MAX);
        let sum = u32::from(self.0) * (max - progress) + u32::from(to.0) * progress;
        Self((sum / max) as u16)
    }

    /// The amount from 0 to 1, for sound.
    #[must_use]
    pub fn fraction(self) -> f32 {
        f32::from(self.0) / f32::from(Self::MAX)
    }
}

impl TryFrom<u16> for Amount {
    type Error = AmountOutOfRange;

    fn try_from(thousandths: u16) -> Result<Self, AmountOutOfRange> {
        if thousandths <= Self::MAX {
            Ok(Self(thousandths))
        } else {
            Err(AmountOutOfRange)
        }
    }
}

/// An amount is above its maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("an amount must be from 0 to 1000 thousandths")]
pub struct AmountOutOfRange;

/// The level of an element: a range it wanders within, or a fixed value when both ends are equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(try_from = "LevelRangeFields")]
pub struct LevelRange {
    low: Amount,
    high: Amount,
}

impl LevelRange {
    pub(super) const fn between(low: u16, high: u16) -> Self {
        assert!(low <= high);
        Self {
            low: Amount::permille(low),
            high: Amount::permille(high),
        }
    }

    /// A range from `low` to `high`, which must not be below `low`.
    ///
    /// # Errors
    ///
    /// When `high` is below `low`.
    pub fn new(low: Amount, high: Amount) -> Result<Self, LevelRangeReversed> {
        if low <= high {
            Ok(Self { low, high })
        } else {
            Err(LevelRangeReversed)
        }
    }

    /// The quietest level.
    #[must_use]
    pub const fn low(self) -> Amount {
        self.low
    }

    /// The loudest level.
    #[must_use]
    pub const fn high(self) -> Amount {
        self.high
    }

    /// Whether the element can be heard at all.
    #[must_use]
    pub const fn is_on(self) -> bool {
        self.high.0 > 0
    }
}

/// How a [`LevelRange`] arrives, before its ends are compared.
#[derive(Deserialize)]
struct LevelRangeFields {
    low: Amount,
    high: Amount,
}

impl TryFrom<LevelRangeFields> for LevelRange {
    type Error = LevelRangeReversed;

    fn try_from(fields: LevelRangeFields) -> Result<Self, LevelRangeReversed> {
        Self::new(fields.low, fields.high)
    }
}

/// A level range ends below its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the low end of a level range must not be above its high end")]
pub struct LevelRangeReversed;

/// How the bass plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum BassStyle {
    /// Long, smooth notes.
    Long,
    /// Short, repeating patterns.
    Plucked,
}

/// The value of every control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Controls {
    /// Level of each element.
    pub levels: PerElement<LevelRange>,
    /// Instruments each element may use.
    pub instruments: PerElement<InstrumentSet>,
    /// Brightness of the whole sound.
    pub brightness: Amount,
    /// Speed of the beat.
    pub tempo: Tempo,
    /// How many occasional events happen.
    pub eventfulness: Amount,
    /// How far and how often harmony and instruments change.
    pub temperature: Amount,
    /// From free-floating to clearly pulsed.
    pub pulse: Amount,
    /// How the bass plays.
    pub bass_style: BassStyle,
    /// The home note.
    pub key: PitchClass,
    /// The scale on that note.
    pub mode: Mode,
    /// Whether the key may move over time.
    pub key_may_change: bool,
    /// Whether the mode may move over time.
    pub mode_may_change: bool,
    /// Level of the shared reverb.
    pub reverb: Amount,
    /// Level of the shared echo.
    pub echo: Amount,
}

/// A new value for one control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum ControlChange {
    /// Sets [`Controls::levels`] for one element.
    Level {
        /// The element to change.
        element: Element,
        /// Its new level.
        range: LevelRange,
    },
    /// Sets [`Controls::instruments`] for one element.
    Instruments {
        /// The element to change.
        element: Element,
        /// The instruments it may use from now on.
        allowed: InstrumentSet,
    },
    /// Sets [`Controls::brightness`].
    Brightness(Amount),
    /// Sets [`Controls::tempo`].
    Tempo(Tempo),
    /// Sets [`Controls::eventfulness`].
    Eventfulness(Amount),
    /// Sets [`Controls::temperature`].
    Temperature(Amount),
    /// Sets [`Controls::pulse`].
    Pulse(Amount),
    /// Sets [`Controls::bass_style`].
    BassStyle(BassStyle),
    /// Sets [`Controls::key`].
    Key(PitchClass),
    /// Sets [`Controls::mode`].
    Mode(Mode),
    /// Sets [`Controls::key_may_change`].
    KeyMayChange(bool),
    /// Sets [`Controls::mode_may_change`].
    ModeMayChange(bool),
    /// Sets [`Controls::reverb`].
    Reverb(Amount),
    /// Sets [`Controls::echo`].
    Echo(Amount),
}

impl Controls {
    /// Changes one control.
    ///
    /// # Errors
    ///
    /// When the element cannot use the instruments it is given. Nothing changes then.
    pub fn apply(&mut self, change: ControlChange) -> Result<(), ControlError> {
        match change {
            ControlChange::Level { element, range } => self.levels[element] = range,
            ControlChange::Instruments { element, allowed } => {
                if allowed.is_empty() {
                    return Err(ControlError::NoInstrument);
                }
                if !allowed.is_subset_of(InstrumentSet::all_for(element)) {
                    return Err(ControlError::WrongElement);
                }
                self.instruments[element] = allowed;
            }
            ControlChange::Brightness(amount) => self.brightness = amount,
            ControlChange::Tempo(tempo) => self.tempo = tempo,
            ControlChange::Eventfulness(amount) => self.eventfulness = amount,
            ControlChange::Temperature(amount) => self.temperature = amount,
            ControlChange::Pulse(amount) => self.pulse = amount,
            ControlChange::BassStyle(style) => self.bass_style = style,
            ControlChange::Key(key) => self.key = key,
            ControlChange::Mode(mode) => self.mode = mode,
            ControlChange::KeyMayChange(allowed) => self.key_may_change = allowed,
            ControlChange::ModeMayChange(allowed) => self.mode_may_change = allowed,
            ControlChange::Reverb(amount) => self.reverb = amount,
            ControlChange::Echo(amount) => self.echo = amount,
        }
        Ok(())
    }

    /// The controls on the way from these to others, after some thousandths of it.
    pub(super) fn blend(&self, to: &Self, progress: u32) -> Self {
        let amount = |from: Amount, to: Amount| from.towards(to, progress);
        let leaves = |element: Element| self.levels[element].is_on() && !to.levels[element].is_on();
        let levels = PerElement::from_fn(|element| {
            let (from, to) = (self.levels[element], to.levels[element]);
            let high = amount(from.high, to.high);
            LevelRange {
                low: amount(from.low, to.low),
                // An element that enters or leaves plays all the while, so that its level alone
                // decides nothing about the notes.
                high: high.max(Amount(u16::from(from.is_on() || to.is_on()))),
            }
        });
        Self {
            levels,
            instruments: PerElement::from_fn(|element| {
                if leaves(element) {
                    self.instruments[element]
                } else {
                    to.instruments[element]
                }
            }),
            brightness: amount(self.brightness, to.brightness),
            eventfulness: amount(self.eventfulness, to.eventfulness),
            pulse: amount(self.pulse, to.pulse),
            bass_style: if leaves(Element::Bass) {
                self.bass_style
            } else {
                to.bass_style
            },
            reverb: amount(self.reverb, to.reverb),
            echo: amount(self.echo, to.echo),
            ..*to
        }
    }

    /// What the composer may see of these controls.
    #[must_use]
    pub const fn musical(&self, course: Course) -> MusicalControls<'_> {
        MusicalControls {
            controls: self,
            course,
        }
    }
}

/// Why a control change was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ControlError {
    /// The set of allowed instruments is empty.
    #[error("an element needs at least one instrument")]
    NoInstrument,
    /// The set holds an instrument of another element.
    #[error("the element cannot use one of these instruments")]
    WrongElement,
}

/// The controls that shape the music, without those that only shape the sound.
///
/// The composer gets this view instead of [`Controls`], so that moving a level or an effect cannot
/// change a note. Of the levels it shows only whether an element is on.
#[derive(Debug, Clone, Copy)]
pub struct MusicalControls<'a> {
    controls: &'a Controls,
    course: Course,
}

impl MusicalControls<'_> {
    /// Where harmony and instruments are heading.
    #[must_use]
    pub const fn course(self) -> Course {
        self.course
    }

    /// Whether the element plays at all.
    #[must_use]
    pub fn is_on(self, element: Element) -> bool {
        self.controls.levels[element].is_on()
    }

    /// Instruments the element may use. Empty when the engine has none for it.
    #[must_use]
    pub fn instruments(self, element: Element) -> InstrumentSet {
        self.controls.instruments[element]
    }

    /// Speed of the beat.
    #[must_use]
    pub const fn tempo(self) -> Tempo {
        self.controls.tempo
    }

    /// How many occasional events happen.
    #[must_use]
    pub const fn eventfulness(self) -> Amount {
        self.controls.eventfulness
    }

    /// How far and how often harmony and instruments change.
    #[must_use]
    pub const fn temperature(self) -> Amount {
        self.controls.temperature
    }

    /// From free-floating to clearly pulsed.
    #[must_use]
    pub const fn pulse(self) -> Amount {
        self.controls.pulse
    }

    /// How the bass plays.
    #[must_use]
    pub const fn bass_style(self) -> BassStyle {
        self.controls.bass_style
    }

    /// The home note.
    #[must_use]
    pub const fn key(self) -> PitchClass {
        self.controls.key
    }

    /// The scale on the home note.
    #[must_use]
    pub const fn mode(self) -> Mode {
        self.controls.mode
    }

    /// Whether the key may move over time.
    #[must_use]
    pub const fn key_may_change(self) -> bool {
        self.controls.key_may_change
    }

    /// Whether the mode may move over time.
    #[must_use]
    pub const fn mode_may_change(self) -> bool {
        self.controls.mode_may_change
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{instruments::InstrumentId, scenes::Scene};

    #[test]
    fn amounts_and_ranges_accept_exactly_their_range() {
        assert_eq!(Amount::try_from(1000).map(Amount::thousandths), Ok(1000));
        assert_eq!(Amount::try_from(1001), Err(AmountOutOfRange));
        let (low, high) = (Amount(200), Amount(300));
        assert!(LevelRange::new(low, high).is_ok());
        assert!(LevelRange::new(low, low).is_ok());
        assert_eq!(LevelRange::new(high, low), Err(LevelRangeReversed));
    }

    #[test]
    fn element_is_on_while_its_range_reaches_above_zero() {
        assert!(!LevelRange::between(0, 0).is_on());
        assert!(LevelRange::between(0, 1).is_on());
    }

    #[test]
    fn each_change_sets_its_own_control() {
        let mut controls = Scene::Everyday.controls();
        let range = LevelRange::between(100, 150);
        let changes = [
            ControlChange::Level {
                element: Element::Bells,
                range,
            },
            ControlChange::Brightness(Amount(1)),
            ControlChange::Tempo(Tempo::MAX),
            ControlChange::Eventfulness(Amount(2)),
            ControlChange::Temperature(Amount(3)),
            ControlChange::Pulse(Amount(4)),
            ControlChange::BassStyle(BassStyle::Plucked),
            ControlChange::Key(PitchClass::D.up(1)),
            ControlChange::Mode(Mode::Lydian),
            ControlChange::KeyMayChange(true),
            ControlChange::ModeMayChange(false),
            ControlChange::Reverb(Amount(5)),
            ControlChange::Echo(Amount(6)),
        ];
        for change in changes {
            controls.apply(change).expect("a valid change");
        }

        let mut levels = Scene::Everyday.controls().levels;
        levels[Element::Bells] = range;
        let expected = Controls {
            levels,
            instruments: Scene::Everyday.controls().instruments,
            brightness: Amount(1),
            tempo: Tempo::MAX,
            eventfulness: Amount(2),
            temperature: Amount(3),
            pulse: Amount(4),
            bass_style: BassStyle::Plucked,
            key: PitchClass::D.up(1),
            mode: Mode::Lydian,
            key_may_change: true,
            mode_may_change: false,
            reverb: Amount(5),
            echo: Amount(6),
        };
        assert_eq!(controls, expected);
    }

    #[test]
    fn element_accepts_only_its_own_instruments() {
        let mut controls = Scene::Everyday.controls();
        let before = controls;
        let mut allow = |element, allowed: &[InstrumentId]| {
            let allowed = allowed.iter().copied().collect();
            controls.apply(ControlChange::Instruments { element, allowed })
        };
        assert_eq!(allow(Element::Drone, &[]), Err(ControlError::NoInstrument));
        assert_eq!(
            allow(Element::Bells, &[InstrumentId::SlowOrgan]),
            Err(ControlError::WrongElement)
        );
        assert_eq!(allow(Element::Drone, &[InstrumentId::SoftReed]), Ok(()));
        let mut expected = before;
        expected.instruments[Element::Drone] = [InstrumentId::SoftReed].into_iter().collect();
        assert_eq!(controls, expected);
    }
}
