//! Test implementations of the traits of the search (design doc, section 13): an evaluation by
//! material alone, a policy that records its calls, a policy that refuses every pruning, and an
//! observer that keeps every report.

use std::cell::RefCell;

use beast_core::position::Position;
use beast_core::types::{Color, Depth, PieceKind, Score};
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
    /// The answer of `allow_null_move`.
    pub(crate) null_move: bool,
    /// The depth of every call of `allow_null_move`, in order.
    pub(crate) null_calls: RefCell<Vec<Depth>>,
    /// The answer of `allow_futility`.
    pub(crate) futility: bool,
    /// The facts and depth of every call of `allow_futility`, in order.
    pub(crate) futility_calls: RefCell<Vec<(MoveFacts, Depth)>>,
    /// The answer of `lmr_adjustment`.
    pub(crate) lmr: i32,
    /// The facts and depth of every call of `lmr_adjustment`, in order.
    pub(crate) lmr_calls: RefCell<Vec<(MoveFacts, Depth)>>,
}

impl RecordingPolicy {
    /// A policy whose draw score is `draw` and whose threshold is the classical 0, with no calls
    /// yet.
    pub(crate) const fn new(draw: Score) -> Self {
        Self::with_threshold(draw, 0)
    }

    /// A policy whose draw score is `draw` and whose threshold is `threshold`, which allows every
    /// pruning, with no calls yet.
    pub(crate) const fn with_threshold(draw: Score, threshold: i32) -> Self {
        Self {
            draw,
            threshold,
            draw_calls: RefCell::new(Vec::new()),
            threshold_calls: RefCell::new(Vec::new()),
            null_move: true,
            null_calls: RefCell::new(Vec::new()),
            futility: true,
            futility_calls: RefCell::new(Vec::new()),
            lmr: 0,
            lmr_calls: RefCell::new(Vec::new()),
        }
    }

    /// The classical policy that allows null-move pruning when `null_move` is set, futility
    /// pruning when `futility` is, and late move reductions when `reductions` is, with no calls
    /// yet; refused reductions are cancelled by the lowest adjustment.
    pub(crate) const fn pruning(null_move: bool, futility: bool, reductions: bool) -> Self {
        let mut policy = Self::new(Score::DRAW);
        policy.null_move = null_move;
        policy.futility = futility;
        policy.lmr = if reductions { 0 } else { i32::MIN };
        policy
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

    fn allow_null_move(&self, depth: Depth) -> bool {
        self.null_calls.borrow_mut().push(depth);
        self.null_move
    }

    fn allow_futility(&self, facts: &MoveFacts, depth: Depth) -> bool {
        self.futility_calls.borrow_mut().push((*facts, depth));
        self.futility
    }

    fn lmr_adjustment(&self, facts: &MoveFacts, depth: Depth) -> i32 {
        self.lmr_calls.borrow_mut().push((*facts, depth));
        self.lmr
    }
}

/// A policy behind a reference, so that a test reads what a [`RecordingPolicy`] recorded after
/// the searcher that owned it is gone.
impl<P: SearchPolicy> SearchPolicy for &P {
    fn qsearch_see_threshold(&self, facts: &MoveFacts) -> i32 {
        (**self).qsearch_see_threshold(facts)
    }

    fn draw_score(&self, us: Color) -> Score {
        (**self).draw_score(us)
    }

    fn allow_null_move(&self, depth: Depth) -> bool {
        (**self).allow_null_move(depth)
    }

    fn allow_futility(&self, facts: &MoveFacts, depth: Depth) -> bool {
        (**self).allow_futility(facts, depth)
    }

    fn lmr_adjustment(&self, facts: &MoveFacts, depth: Depth) -> i32 {
        (**self).lmr_adjustment(facts, depth)
    }
}

/// The classical policy with every pruning and reduction refused, so that the search visits the
/// nodes it visited before them (ADR 0051).
#[derive(Copy, Clone, Debug, Default)]
pub(crate) struct NoPruning;

/// The classical defaults, with every pruning refused.
impl SearchPolicy for NoPruning {
    fn allow_null_move(&self, _depth: Depth) -> bool {
        false
    }

    fn allow_futility(&self, _facts: &MoveFacts, _depth: Depth) -> bool {
        false
    }

    fn lmr_adjustment(&self, _facts: &MoveFacts, _depth: Depth) -> i32 {
        i32::MIN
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
