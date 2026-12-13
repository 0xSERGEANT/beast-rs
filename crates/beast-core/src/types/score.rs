//! Scores from the side to move's perspective. Mates take `MATE - ply` with `MATE` = 32 000 and the
//! ply bounded by `Ply::MAX`; centipawn scores are clamped below that range, so they never read as
//! mates, and every score fits in an `i16`. `-Score::mate_in(ply)` is being mated. `to_uci` prints
//! `cp N` or `mate N` in full moves.

use std::ops::Neg;

use super::Ply;

/// The value of mate at the root itself; `Score::mate_in(ply)` is `MATE - ply`.
const MATE: i32 = 32_000;
/// The lowest mate value, `MATE - Ply::MAX`; centipawn scores stay below it.
const MATE_BOUND: i32 = MATE - Ply::MAX.get() as i32;
/// The largest centipawn magnitude; [`Score::cp`] clamps to `±MAX_CENTIPAWNS`.
const MAX_CENTIPAWNS: i32 = MATE_BOUND - 1;

/// A score from the side to move's perspective: centipawns, or a forced mate.
///
/// Mates occupy a separate range above every centipawn score, so ordinary comparison works: a
/// faster mate is better than a slower one, and any mate is better than any centipawn score. The
/// side to move being mated is the negated score, below every centipawn score. Every value lies
/// within `±32 000`, so it fits in an `i16`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Score(i32);

impl Score {
    /// A drawn position: zero centipawns.
    pub const DRAW: Self = Self(0);

    /// A centipawn score, clamped to `±31 744` so that it never reads as a mate.
    #[must_use]
    pub const fn cp(centipawns: i32) -> Self {
        Self(if centipawns > MAX_CENTIPAWNS {
            MAX_CENTIPAWNS
        } else if centipawns < -MAX_CENTIPAWNS {
            -MAX_CENTIPAWNS
        } else {
            centipawns
        })
    }

    /// The side to move mates in `ply` plies from the root. Being mated in `ply` plies is
    /// `-Score::mate_in(ply)`.
    #[must_use]
    pub const fn mate_in(ply: Ply) -> Self {
        Self(MATE - ply.get() as i32)
    }

    /// The score of `value`: centipawns, or a mate for a value within `Ply::MAX` of `±32 000`;
    /// `None` beyond `±32 000` (ADR 0041). Unlike [`Score::cp`] it does not clamp, so
    /// `Score::from_raw(s.get()) == Some(s)` for every score.
    #[must_use]
    pub const fn from_raw(value: i32) -> Option<Self> {
        if value >= -MATE && value <= MATE {
            Some(Self(value))
        } else {
            None
        }
    }

    /// The value of the score: centipawns, or `±(32 000 - ply)` for a mate (ADR 0041). Use
    /// [`Score::is_mate`] to tell the two apart.
    #[must_use]
    pub const fn get(self) -> i32 {
        self.0
    }

    /// Whether the score is a forced mate for either side.
    #[must_use]
    pub const fn is_mate(self) -> bool {
        self.0 >= MATE_BOUND || self.0 <= -MATE_BOUND
    }

    /// The score in UCI form: `cp 35` for centipawns, or `mate N` with `N` in full moves, negative
    /// when the side to move is being mated (`mate -2`).
    #[must_use]
    pub fn to_uci(self) -> String {
        match self.0 {
            score if score >= MATE_BOUND => format!("mate {}", (MATE - score + 1) / 2),
            score if score <= -MATE_BOUND => format!("mate {}", -(MATE + score) / 2),
            centipawns => format!("cp {centipawns}"),
        }
    }
}

/// The same score from the opponent's perspective: a mate for one side is being mated for the
/// other.
impl Neg for Score {
    type Output = Self;

    fn neg(self) -> Self {
        Self(-self.0)
    }
}

#[cfg(test)]
mod tests {
    //! Mate arithmetic of `Score`: ordering, clamping, negation and the UCI form.

    use proptest::prelude::*;

    use super::*;
    use crate::testing::ply;

    /// A faster mate is better for the winner and worse for the loser.
    #[test]
    fn faster_mate_is_better() {
        for n in 0..Ply::MAX.get() {
            assert!(Score::mate_in(ply(n)) > Score::mate_in(ply(n + 1)));
            assert!(-Score::mate_in(ply(n)) < -Score::mate_in(ply(n + 1)));
        }
    }

    /// Every mate score is a mate for both signs, and every score fits in an `i16`.
    #[test]
    fn mate_scores_are_mates_and_fit_in_i16() {
        for n in 0..=Ply::MAX.get() {
            let mate = Score::mate_in(ply(n));
            assert!(mate.is_mate() && (-mate).is_mate());
            assert!(i16::try_from(mate.0).is_ok());
        }
        assert!(i16::try_from(Score::cp(i32::MAX).0).is_ok());
        assert!(i16::try_from(Score::cp(i32::MIN).0).is_ok());
    }

    /// UCI prints centipawns, and mates in full moves, negative when being mated.
    #[test]
    fn uci_form() {
        assert_eq!(Score::DRAW.to_uci(), "cp 0");
        assert_eq!(Score::cp(-35).to_uci(), "cp -35");
        assert_eq!(Score::mate_in(ply(1)).to_uci(), "mate 1");
        assert_eq!(Score::mate_in(ply(2)).to_uci(), "mate 1");
        assert_eq!(Score::mate_in(ply(3)).to_uci(), "mate 2");
        assert_eq!((-Score::mate_in(ply(0))).to_uci(), "mate 0");
        assert_eq!((-Score::mate_in(ply(2))).to_uci(), "mate -1");
        assert_eq!((-Score::mate_in(ply(4))).to_uci(), "mate -2");
    }

    /// Clamping stops exactly below the mate range.
    #[test]
    fn clamping_stops_below_mates() {
        assert_eq!(Score::cp(i32::MAX), Score::cp(31_744));
        assert_eq!(Score::cp(i32::MIN), Score::cp(-31_744));
        assert!(Score::cp(i32::MAX) < Score::mate_in(Ply::MAX));
    }

    /// `from_raw` accepts every value within ±32 000, refuses the next one, and reads the mate
    /// range as mates.
    #[test]
    fn raw_values() {
        assert_eq!(Score::from_raw(32_000), Some(Score::mate_in(Ply::ZERO)));
        assert_eq!(Score::from_raw(-32_000), Some(-Score::mate_in(Ply::ZERO)));
        assert_eq!(Score::from_raw(32_001), None);
        assert_eq!(Score::from_raw(-32_001), None);
        assert_eq!(Score::from_raw(0), Some(Score::DRAW));
        assert_eq!(Score::mate_in(Ply::MAX).get(), 31_745);
        assert!(Score::from_raw(31_745).is_some_and(Score::is_mate));
        assert!(Score::from_raw(31_744).is_some_and(|s| !s.is_mate()));
        assert_eq!(Score::cp(-250).get(), -250);
    }

    proptest! {
        #![proptest_config(crate::test_support::config())]

        /// Every score reads back from its value, centipawns and mates alike.
        #[test]
        fn raw_values_round_trip(centipawns in any::<i32>(), n in 0..=Ply::MAX.get(), mated: bool) {
            let ply = Ply::new(n).unwrap_or(Ply::MAX);
            let mate = if mated { -Score::mate_in(ply) } else { Score::mate_in(ply) };
            for score in [Score::cp(centipawns), mate] {
                prop_assert_eq!(Score::from_raw(score.get()), Some(score));
            }
        }

        /// No centipawn value reads as a mate or reaches a mate score of either sign.
        #[test]
        fn centipawns_never_reach_mates(centipawns in any::<i32>(), n in 0..=Ply::MAX.get()) {
            let score = Score::cp(centipawns);
            prop_assert!(!score.is_mate());
            prop_assert!(score < Score::mate_in(ply(n)));
            prop_assert!(score > -Score::mate_in(ply(n)));
        }

        /// Centipawns inside the range are kept unchanged.
        #[test]
        fn centipawns_in_range_are_kept(centipawns in -31_744..=31_744i32) {
            prop_assert_eq!(Score::cp(centipawns).to_uci(), format!("cp {centipawns}"));
        }

        /// Negation is its own inverse and reverses the order.
        #[test]
        fn negation_reverses_order(a in any::<i32>(), b in any::<i32>()) {
            let (a, b) = (Score::cp(a), Score::cp(b));
            prop_assert_eq!(-(-a), a);
            prop_assert_eq!(a < b, -a > -b);
        }
    }
}
