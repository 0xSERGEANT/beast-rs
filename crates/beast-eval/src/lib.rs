//! Layer 3 of the beast-rs engine: position evaluation.
//!
//! [`Evaluator`] is all that the search knows of an evaluation: a score of a position from the
//! perspective of the side to move. With the `classical` feature, on by default,
//! [`ClassicalEval`] is the classical tapered evaluation (ADR 0011): a sum of terms whose weights
//! are an [`EvalParams`] read from TOML, recomputed from scratch for every position (ADR 0008).
//! It reads the position only through the Position API and `SquareSet`.

#![warn(clippy::missing_docs_in_private_items)]

use beast_core::position::Position;
use beast_core::types::Score;

#[cfg(feature = "classical")]
mod classical;

#[cfg(feature = "classical")]
pub use classical::{
    AttackWeights, ClassicalEval, EvalParams, EvalTrace, InitiativeParams, KingSafetyParams,
    MaterialParams, MobilityParams, ParamsError, PawnParams, PsqtParams, SquareTable, Term,
};

/// An evaluation of positions, the one interface between the search and the evaluation.
///
/// `evaluate` takes `&mut self` so that an implementation may keep a cache of its own.
pub trait Evaluator {
    /// The score of `pos` from the perspective of the side to move: positive when the side to
    /// move stands better.
    fn evaluate(&mut self, pos: &Position) -> Score;
}
