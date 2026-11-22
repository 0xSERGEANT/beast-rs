//! Remaining search depth (`Depth`, may be negative) and distance from the root (`Ply`, at most
//! `Ply::MAX` = 255). They are separate types, so the two units do not mix in arithmetic.

use std::ops::{Add, Sub};

/// Remaining search depth in plies.
///
/// Depth may go below zero inside quiescence search. It is a different unit from [`Ply`]: adding a
/// `Ply` to a `Depth` does not compile.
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
