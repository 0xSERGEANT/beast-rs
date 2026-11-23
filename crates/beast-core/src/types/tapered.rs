//! Game phase from 24 (`Phase::MIDGAME`, all pieces on the board) to 0 (`Phase::ENDGAME`), and
//! `TaperedScore`, a middlegame/endgame pair that `taper` blends linearly by phase, rounding toward
//! zero. `TaperedScore` adds, subtracts, negates, sums and scales component-wise.

use std::iter::Sum;
use std::ops::{Add, AddAssign, Mul, Neg, Sub};

/// The game phase: how much material is left, from [`Phase::MIDGAME`] (24) to
/// [`Phase::ENDGAME`] (0).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Phase(u8);

impl Phase {
    /// All pieces on the board: phase 24.
    pub const MIDGAME: Self = Self(24);
    /// Only kings and pawns left: phase 0.
    pub const ENDGAME: Self = Self(0);

    /// The phase `0..=24`; `None` for any larger value.
    #[must_use]
    pub const fn new(value: u8) -> Option<Self> {
        if value <= Self::MIDGAME.0 {
            Some(Self(value))
        } else {
            None
        }
    }

    /// The phase as a number, `0..=24`.
    #[must_use]
    pub const fn value(self) -> u8 {
        self.0
    }
}

/// A pair of middlegame and endgame values, blended by [`TaperedScore::taper`].
///
/// Every evaluation weight is a `TaperedScore`, so a term can matter more in the middlegame than in
/// the endgame, or the other way round. The arithmetic operators work on both values separately,
/// and an iterator of scores can be summed: `terms.into_iter().sum::<TaperedScore>()`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct TaperedScore {
    /// The middlegame value.
    mg: i32,
    /// The endgame value.
    eg: i32,
}

impl TaperedScore {
    /// Zero in both phases; also the [`Default`].
    pub const ZERO: Self = Self::new(0, 0);

    /// A pair of the middlegame value `mg` and the endgame value `eg`.
    #[must_use]
    pub const fn new(mg: i32, eg: i32) -> Self {
        Self { mg, eg }
    }

    /// The middlegame value.
    #[must_use]
    pub const fn mg(self) -> i32 {
        self.mg
    }

    /// The endgame value.
    #[must_use]
    pub const fn eg(self) -> i32 {
        self.eg
    }

    /// The middlegame value at [`Phase::MIDGAME`], the endgame value at [`Phase::ENDGAME`], and a
    /// linear blend in between: `(mg * phase + eg * (24 - phase)) / 24`, rounded toward zero.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the blend is a weighted average of two i32 values, so it fits in i32"
    )]
    #[must_use]
    pub const fn taper(self, phase: Phase) -> i32 {
        let full = Phase::MIDGAME.value() as i64;
        let phase = phase.value() as i64;
        let blend = (self.mg as i64 * phase + self.eg as i64 * (full - phase)) / full;
        blend as i32
    }
}

/// Adds the middlegame and the endgame values separately.
impl Add for TaperedScore {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.mg + rhs.mg, self.eg + rhs.eg)
    }
}

/// Adds `rhs` in place, both values separately.
impl AddAssign for TaperedScore {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

/// Subtracts the middlegame and the endgame values separately: White's terms minus Black's.
impl Sub for TaperedScore {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.mg - rhs.mg, self.eg - rhs.eg)
    }
}

/// Negates both values: the same score from the other side's perspective.
impl Neg for TaperedScore {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.mg, -self.eg)
    }
}

/// Multiplies both values by a count, such as the number of pieces a term applies to.
impl Mul<i32> for TaperedScore {
    type Output = Self;

    fn mul(self, rhs: i32) -> Self {
        Self::new(self.mg * rhs, self.eg * rhs)
    }
}

/// The component-wise sum; [`TaperedScore::ZERO`] for an empty iterator.
impl Sum for TaperedScore {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, Add::add)
    }
}

#[cfg(test)]
mod tests {
    //! Phase bounds and the blending and arithmetic of `TaperedScore`.

    use super::*;

    /// Phases above 24 are rejected.
    #[test]
    fn phase_is_bounded() {
        assert_eq!(Phase::new(24), Some(Phase::MIDGAME));
        assert_eq!(Phase::new(0), Some(Phase::ENDGAME));
        assert_eq!(Phase::new(25), None);
    }

    /// The blend is the middlegame value at 24, the endgame value at 0, linear in between.
    #[test]
    fn taper_blends_linearly() {
        let score = TaperedScore::new(100, -20);
        assert_eq!(score.taper(Phase::MIDGAME), 100);
        assert_eq!(score.taper(Phase::ENDGAME), -20);
        assert_eq!(score.taper(Phase::new(12).unwrap()), 40);
        assert_eq!(score.taper(Phase::new(1).unwrap()), -15);
    }

    /// The operators work on both values separately; an empty sum is zero.
    #[test]
    fn arithmetic_is_component_wise() {
        let a = TaperedScore::new(10, 20);
        let b = TaperedScore::new(1, 2);
        assert_eq!(a + b, TaperedScore::new(11, 22));
        assert_eq!(a - b, TaperedScore::new(9, 18));
        assert_eq!(-a, TaperedScore::new(-10, -20));
        assert_eq!(a * 3, TaperedScore::new(30, 60));
        let mut c = a;
        c += b;
        assert_eq!(c, a + b);
        assert_eq!([a, b].into_iter().sum::<TaperedScore>(), a + b);
        assert_eq!(
            std::iter::empty::<TaperedScore>().sum::<TaperedScore>(),
            TaperedScore::ZERO
        );
        assert_eq!((a.mg(), a.eg()), (10, 20));
    }
}
