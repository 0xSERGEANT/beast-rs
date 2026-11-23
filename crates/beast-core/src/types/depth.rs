//! Remaining search depth (`Depth`, may be negative) and distance from the root (`Ply`, at most
//! `Ply::MAX` = 255). They are separate types, so the two units do not mix in arithmetic.

use std::ops::{Add, Sub};

/// Remaining search depth in plies.
///
/// Depth may go below zero inside quiescence search. It is a different unit from [`Ply`]: adding a
/// `Ply` to a `Depth` does not compile.
///
/// ```compile_fail
/// use beast_core::types::{Depth, Ply};
///
/// let _ = Depth::ONE + Ply::ZERO;
/// ```
///
/// Depths of the same unit add and subtract:
///
/// ```
/// use beast_core::types::Depth;
///
/// assert_eq!((Depth::new(3) - Depth::ONE).get(), 2);
/// ```
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(transparent)]
pub struct Depth(i32);

impl Depth {
    /// No depth left; also the [`Default`].
    pub const ZERO: Self = Self(0);
    /// One ply: the step by which each recursive call reduces the depth.
    pub const ONE: Self = Self(1);

    /// A depth of `plies` plies.
    #[must_use]
    pub const fn new(plies: i32) -> Self {
        Self(plies)
    }

    /// The depth in plies.
    #[must_use]
    pub const fn get(self) -> i32 {
        self.0
    }
}

/// The sum of two depths.
impl Add for Depth {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

/// The difference of two depths, which may be negative.
impl Sub for Depth {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0)
    }
}

/// Distance from the search root in plies, `0..=Ply::MAX`.
///
/// The bound keeps per-ply tables (killer moves, the search stack) small and makes every mate score
/// fit in an `i16` ([`Score`](super::Score)), which compressed transposition table entries rely on.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(transparent)]
pub struct Ply(u16);

impl Ply {
    /// The root itself; also the [`Default`].
    pub const ZERO: Self = Self(0);
    /// The deepest ply the search can reach: 255.
    pub const MAX: Self = Self(255);

    /// A distance of `plies` plies; `None` beyond [`Ply::MAX`].
    #[must_use]
    pub const fn new(plies: u16) -> Option<Self> {
        if plies <= Self::MAX.0 {
            Some(Self(plies))
        } else {
            None
        }
    }

    /// The distance in plies, `0..=255`.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    /// One ply further from the root; `None` beyond [`Ply::MAX`].
    #[must_use]
    pub const fn next(self) -> Option<Self> {
        Self::new(self.0 + 1)
    }
}

#[cfg(test)]
mod tests {
    //! Bounds of `Ply` and the arithmetic of `Depth`.

    use super::*;

    /// `Ply` accepts `0..=255` and steps up to `Ply::MAX`, but not beyond.
    #[test]
    fn ply_is_bounded() {
        assert_eq!(Ply::new(255), Some(Ply::MAX));
        assert_eq!(Ply::new(256), None);
        assert_eq!(Ply::MAX.next(), None);
        assert_eq!(Ply::ZERO.next(), Ply::new(1));
        assert_eq!(Ply::default(), Ply::ZERO);
    }

    /// Depths add and subtract, and may go below zero.
    #[test]
    fn depth_arithmetic() {
        let three = Depth::new(3);
        assert_eq!((three + Depth::ONE).get(), 4);
        assert_eq!((Depth::ONE - three).get(), -2);
        assert_eq!(Depth::default(), Depth::ZERO);
        assert!(Depth::ZERO < Depth::ONE);
    }
}
