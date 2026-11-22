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
