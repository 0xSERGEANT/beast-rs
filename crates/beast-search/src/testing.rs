//! Test implementations of the traits of the search (design doc, section 13): an evaluation by
//! material alone, a policy that records its calls, and an observer that keeps every report.

use std::cell::RefCell;

use beast_core::position::Position;
use beast_core::types::{Color, PieceKind, Score};
use beast_eval::Evaluator;

use crate::{IterationInfo, MoveFacts, SearchObserver, SearchPolicy};

/// The kinds of piece that carry material.
const KINDS: [PieceKind; 5] = [
    PieceKind::Pawn,
    PieceKind::Knight,
    PieceKind::Bishop,
    PieceKind::Rook,
    PieceKind::Queen,
];

/// An evaluation by material alone, with the values of `PieceKind::value_hint`.
#[derive(Copy, Clone, Debug, Default)]
pub(crate) struct MaterialEval;

/// The material of the side to move minus that of the other side.
impl Evaluator for MaterialEval {
    fn evaluate(&mut self, pos: &Position) -> Score {
        let material = |color| -> i32 {
            KINDS
                .iter()
                .map(|&kind| kind.value_hint() * pos.pieces(color, kind).len().cast_signed())
                .sum()
        };
        let us = pos.side_to_move();
        Score::cp(material(us) - material(!us))
    }
}

/// A policy that returns a configured draw score and SEE threshold, and records every call.
#[derive(Debug)]
pub(crate) struct RecordingPolicy {
    /// The draw score from the side it is asked about.
    pub(crate) draw: Score,
    /// The SEE threshold of the quiescence search for every move.
    pub(crate) threshold: i32,
    /// The side of every call of `draw_score`, in order.
    pub(crate) draw_calls: RefCell<Vec<Color>>,
    /// The facts of every call of `qsearch_see_threshold`, in order.
    pub(crate) threshold_calls: RefCell<Vec<MoveFacts>>,
}

impl RecordingPolicy {
    /// A policy whose draw score is `draw` and whose threshold is the classical 0, with no calls
    /// yet.
    pub(crate) const fn new(draw: Score) -> Self {
        Self::with_threshold(draw, 0)
    }

    /// A policy whose draw score is `draw` and whose threshold is `threshold`, with no calls yet.
    pub(crate) const fn with_threshold(draw: Score, threshold: i32) -> Self {
        Self {
            draw,
            threshold,
            draw_calls: RefCell::new(Vec::new()),
            threshold_calls: RefCell::new(Vec::new()),
        }
    }
}

/// Records the call and returns the configured value.
impl SearchPolicy for RecordingPolicy {
    fn qsearch_see_threshold(&self, facts: &MoveFacts) -> i32 {
        self.threshold_calls.borrow_mut().push(*facts);
        self.threshold
    }

    fn draw_score(&self, us: Color) -> Score {
        self.draw_calls.borrow_mut().push(us);
        self.draw
    }
}

/// An observer that keeps every report.
#[derive(Debug, Default)]
pub(crate) struct Reports(pub(crate) Vec<IterationInfo>);

/// Keeps the report.
impl SearchObserver for Reports {
    fn on_iteration(&mut self, info: &IterationInfo) {
        self.0.push(info.clone());
    }
}

/// The position of `fen`, which the test knows to be valid.
pub(crate) fn position(fen: &str) -> Position {
    Position::from_fen(fen).unwrap_or_else(|error| panic!("{fen}: {error}"))
}
