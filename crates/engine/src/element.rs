//! The kinds of sound a listener can turn up or down.

use std::ops::{Index, IndexMut};

use serde::{Deserialize, Serialize};

/// One kind of sound, with its own level control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Element {
    /// Broadband bed. Unpitched.
    Noise,
    /// Noise filtered through the current chord.
    TunedNoise,
    /// Root, fifth and octave, moving very slowly.
    Drone,
    /// Wide, slow chords.
    Pads,
    /// Low, mostly root and fifth.
    Bass,
    /// Soft strikes with long tails.
    Bells,
    /// Occasional phrases.
    Leads,
    /// Low thuds, taps and swells. Unpitched.
    Percussion,
}

impl Element {
    /// Every element, in the order of the timeline's rows from the lowest index.
    pub const ALL: [Self; 8] = [
        Self::Noise,
        Self::TunedNoise,
        Self::Drone,
        Self::Pads,
        Self::Bass,
        Self::Bells,
        Self::Leads,
        Self::Percussion,
    ];

    /// Whether one player plays it, on whom every note ends the one before. The others let theirs
    /// overlap.
    #[must_use]
    pub const fn is_one_player(self) -> bool {
        matches!(self, Self::Bass)
    }
}

/// One value for each element, indexed by [`Element`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerElement<T>([T; Element::ALL.len()]);

impl<T> PerElement<T> {
    /// Computes the value of every element.
    pub fn from_fn(value: impl FnMut(Element) -> T) -> Self {
        Self(Element::ALL.map(value))
    }

    /// Every element with its value.
    pub fn iter(&self) -> impl Iterator<Item = (Element, &T)> {
        Element::ALL.into_iter().zip(&self.0)
    }

    /// Every element with its value, for changing.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Element, &mut T)> {
        Element::ALL.into_iter().zip(&mut self.0)
    }
}

impl<T> Index<Element> for PerElement<T> {
    type Output = T;

    fn index(&self, element: Element) -> &T {
        &self.0[element as usize]
    }
}

impl<T> IndexMut<Element> for PerElement<T> {
    fn index_mut(&mut self, element: Element) -> &mut T {
        &mut self.0[element as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_and_iteration_agree() {
        let names = PerElement::from_fn(|element| format!("{element:?}"));
        for (element, name) in names.iter() {
            assert_eq!(*name, format!("{element:?}"));
            assert_eq!(names[element], *name);
        }
    }
}
