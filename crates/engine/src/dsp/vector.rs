//! Numbers that are computed side by side.
//!
//! The compiler turns many loops over arrays into vector instructions, but misses those of a filter,
//! in which every step needs the result of the one before. [`Pair`] and [`Four`] ask for the
//! instructions by name in the browser. Natively they are plain arrays, because there it takes
//! `unsafe` code to load and store vectors. Both give the same results, to the last bit.

#[cfg(target_arch = "wasm32")]
use std::arch::wasm32 as arch;
use std::ops::{Add, Mul, Sub};

/// Defines a vector, with the instructions that the browser has for it.
macro_rules! vector {
    (
        $(#[$doc:meta])*
        $name:ident, [$number:ty; $count:literal], $new:ident($($lane:literal)+), $extract:ident,
        $($operator:ident $method:ident $instruction:ident)+
    ) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy)]
        pub(crate) struct $name(
            #[cfg(target_arch = "wasm32")] arch::v128,
            #[cfg(not(target_arch = "wasm32"))] [$number; $count],
        );

        impl $name {
            /// The same number in every lane.
            #[inline]
            pub(crate) fn splat(number: $number) -> Self {
                Self::from([number; $count])
            }

            /// The numbers of all lanes.
            #[inline]
            pub(crate) fn lanes(self) -> [$number; $count] {
                #[cfg(target_arch = "wasm32")]
                return [$(arch::$extract::<$lane>(self.0)),+];
                #[cfg(not(target_arch = "wasm32"))]
                self.0
            }
        }

        impl From<[$number; $count]> for $name {
            #[inline]
            fn from(lanes: [$number; $count]) -> Self {
                #[cfg(target_arch = "wasm32")]
                return Self(arch::$new($(lanes[$lane]),+));
                #[cfg(not(target_arch = "wasm32"))]
                Self(lanes)
            }
        }

        $(impl $operator for $name {
            type Output = Self;

            #[inline]
            fn $method(self, other: Self) -> Self {
                #[cfg(target_arch = "wasm32")]
                return Self(arch::$instruction(self.0, other.0));
                #[cfg(not(target_arch = "wasm32"))]
                Self(std::array::from_fn(|lane| self.0[lane].$method(other.0[lane])))
            }
        })+
    };
}

vector! {
    /// Two numbers in double precision, such as the left and the right channel.
    Pair, [f64; 2], f64x2(0 1), f64x2_extract_lane,
    Add add f64x2_add
    Sub sub f64x2_sub
    Mul mul f64x2_mul
}

vector! {
    /// Four numbers in single precision.
    Four, [f32; 4], f32x4(0 1 2 3), f32x4_extract_lane,
    Add add f32x4_add
    Sub sub f32x4_sub
    Mul mul f32x4_mul
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lanes_do_not_mix() {
        let (a, b) = ([1.5_f32, -2.0, 3.0, 0.1], [4.0_f32, 0.5, -7.0, 0.2]);
        let [x, y] = [a, b].map(Four::from);
        let each = |of: fn(f32, f32) -> f32| std::array::from_fn(|lane| of(a[lane], b[lane]));
        assert_eq!((x + y).lanes(), each(|a, b| a + b));
        assert_eq!((x - y).lanes(), each(|a, b| a - b));
        assert_eq!((x * y).lanes(), each(|a, b| a * b));
        let pair = Pair::from([0.1, -3.0]) * Pair::splat(2.0) - Pair::from([1.0, 2.0]);
        assert_eq!(pair.lanes(), [0.1 * 2.0 - 1.0, -8.0]);
    }
}
