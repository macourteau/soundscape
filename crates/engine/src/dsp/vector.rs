//! Numbers that are computed side by side.
//!
//! The compiler turns many loops over arrays into vector instructions, but misses those of a filter,
//! in which every step needs the result of the one before. [`Pair`] asks for the instructions by
//! name in the browser. Natively it is a plain array, because there it takes `unsafe` code to load
//! and store vectors. Both give the same results, to the last bit.

#[cfg(target_arch = "wasm32")]
use std::arch::wasm32 as arch;
use std::ops::{Add, Mul, Sub};

/// Two numbers in double precision, such as the left and the right channel.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pair(
    #[cfg(target_arch = "wasm32")] arch::v128,
    #[cfg(not(target_arch = "wasm32"))] [f64; 2],
);

impl Pair {
    /// The same number in both lanes.
    #[inline]
    pub(crate) fn splat(number: f64) -> Self {
        Self::from([number; 2])
    }

    /// The numbers of both lanes.
    #[inline]
    pub(crate) fn lanes(self) -> [f64; 2] {
        #[cfg(target_arch = "wasm32")]
        return [
            arch::f64x2_extract_lane::<0>(self.0),
            arch::f64x2_extract_lane::<1>(self.0),
        ];
        #[cfg(not(target_arch = "wasm32"))]
        self.0
    }
}

impl From<[f64; 2]> for Pair {
    #[inline]
    fn from(lanes: [f64; 2]) -> Self {
        #[cfg(target_arch = "wasm32")]
        return Self(arch::f64x2(lanes[0], lanes[1]));
        #[cfg(not(target_arch = "wasm32"))]
        Self(lanes)
    }
}

/// Defines an operator, with the instruction that the browser has for it.
macro_rules! operator {
    ($operator:ident $method:ident $instruction:ident) => {
        impl $operator for Pair {
            type Output = Self;

            #[inline]
            fn $method(self, other: Self) -> Self {
                #[cfg(target_arch = "wasm32")]
                return Self(arch::$instruction(self.0, other.0));
                #[cfg(not(target_arch = "wasm32"))]
                Self([0, 1].map(|lane| self.0[lane].$method(other.0[lane])))
            }
        }
    };
}

operator!(Add add f64x2_add);
operator!(Sub sub f64x2_sub);
operator!(Mul mul f64x2_mul);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lanes_do_not_mix() {
        let (a, b) = ([1.5, -2.0], [4.0, 0.5]);
        let [x, y] = [a, b].map(Pair::from);
        let each = |of: fn(f64, f64) -> f64| [0, 1].map(|lane| of(a[lane], b[lane]));
        assert_eq!((x + y).lanes(), each(|a, b| a + b));
        assert_eq!((x - y).lanes(), each(|a, b| a - b));
        assert_eq!((x * y).lanes(), each(|a, b| a * b));
        assert_eq!(Pair::splat(2.0).lanes(), [2.0, 2.0]);
    }
}
