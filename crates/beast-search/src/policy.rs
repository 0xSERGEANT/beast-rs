//! [`SearchPolicy`], the extension point through which a style changes the search, the
//! [`MoveFacts`] it decides on, and [`ClassicalPolicy`], the classical engine.

use beast_core::position::Position;
use beast_core::types::{Color, Depth, Move, Score, SquareSet};

/// What the search knows about a move before it makes it, so that a policy decides without
/// looking at the position.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the facts of the design doc, section 9, are four independent answers"
)]
pub struct MoveFacts {
    /// The move captures a piece, en passant included.
    pub is_capture: bool,
    /// The move gives check.
    pub gives_check: bool,
    /// The static exchange of the move loses no material.
    pub see_non_negative: bool,
    /// The moved piece, or the promoted one, attacks the king zone of the opponent from its
    /// destination (ADR 0039).
    pub hits_king_zone: bool,
}

impl MoveFacts {
    /// The facts of the legal move `mv` in `pos`.
    pub(crate) fn new(pos: &Position, mv: Move) -> Self {
        let zone = pos.king_zone(!pos.side_to_move());
        Self {
            is_capture: pos.is_capture(mv),
            gives_check: pos.gives_check(mv),
            see_non_negative: pos.see_ge(mv, 0),
            hits_king_zone: pos.attacks_after(mv) & zone != SquareSet::EMPTY,
        }
    }
}

/// The decisions of the search that a style may change. Every method has the default of the
/// classical engine, so a policy overrides only what it changes.
pub trait SearchPolicy {
    /// The least material, in centipawns, that the quiescence search requires a capture with the
    /// facts `facts` to keep by SEE; a capture below it is skipped (ADR 0038). The default is 0:
    /// only captures that lose material are skipped.
    fn qsearch_see_threshold(&self, facts: &MoveFacts) -> i32 {
        let _ = facts;
        0
    }

    /// The score of a draw from the perspective of `us`, the side to move at the root of the
    /// search (ADR 0038); the search negates it where the other side moves. The default is
    /// [`Score::DRAW`]; a contempt makes it negative.
    fn draw_score(&self, us: Color) -> Score {
        let _ = us;
        Score::DRAW
    }

    /// Whether a node with `depth` plies left, where the rules of null-move pruning would try a
    /// null move, tries it (ADR 0051, ADR 0052). The default is `true`: every such node does.
    fn allow_null_move(&self, depth: Depth) -> bool {
        let _ = depth;
        true
    }

    /// Whether a quiet move with the facts `facts`, which gives no check, is skipped by futility
    /// pruning at a node with `depth` plies left whose evaluation plus the margin does not reach
    /// alpha (ADR 0051, ADR 0053). The default is `true`: every such move is skipped; a style that
    /// attacks keeps, for example, the moves that hit the king zone.
    fn allow_futility(&self, facts: &MoveFacts, depth: Depth) -> bool {
        let _ = (facts, depth);
        true
    }

    /// The plies added to the late move reduction of a quiet move with the facts `facts`, which
    /// gives no check, at a node with `depth` plies left (ADR 0051, ADR 0054); a negative value
    /// reduces less, and the search bounds the sum to [0, depth − 2]. The default is 0: the
    /// reduction of the formula.
    fn lmr_adjustment(&self, facts: &MoveFacts, depth: Depth) -> i32 {
        let _ = (facts, depth);
        0
    }
}

/// The classical engine: every decision of [`SearchPolicy`] at its default.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassicalPolicy;

/// Every method at its default.
impl SearchPolicy for ClassicalPolicy {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The facts of a move: a capture that gives check, one that loses material, one that attacks
    /// the king zone, and a quiet move with none of them.
    #[test]
    fn move_facts() {
        let pos = crate::testing::position("4k3/P7/3p4/4n3/8/8/1Q6/4K2R w K - 0 1");
        let facts = |uci| {
            let mv = pos
                .parse_uci_move(uci)
                .unwrap_or_else(|e| panic!("{uci}: {e}"));
            MoveFacts::new(&pos, mv)
        };
        let all = MoveFacts {
            is_capture: true,
            gives_check: true,
            see_non_negative: false,
            hits_king_zone: true,
        };
        // The queen takes the knight, defended by the pawn, and checks along the diagonal.
        assert_eq!(facts("b2e5"), all);
        assert_eq!(
            facts("h1h8"),
            MoveFacts {
                is_capture: false,
                see_non_negative: true,
                ..all
            }
        );
        // A queen promotion without a capture is no capture, though it is in `Captures`.
        assert_eq!(
            facts("a7a8q"),
            MoveFacts {
                is_capture: false,
                see_non_negative: true,
                ..all
            }
        );
        // The rook on h7 attacks d7 to h7, next to the king.
        assert_eq!(
            facts("h1h7"),
            MoveFacts {
                is_capture: false,
                gives_check: false,
                see_non_negative: true,
                hits_king_zone: true,
            }
        );
        assert_eq!(
            facts("e1d1"),
            MoveFacts {
                see_non_negative: true,
                ..MoveFacts::default()
            }
        );
    }

    /// The classical engine takes every capture that keeps its material.
    #[test]
    fn classical_threshold_is_zero() {
        assert_eq!(
            ClassicalPolicy.qsearch_see_threshold(&MoveFacts::default()),
            0
        );
    }

    /// The classical engine tries a null move wherever the rules allow one.
    #[test]
    fn classical_allows_null_moves() {
        for depth in [3, 8, 40] {
            assert!(ClassicalPolicy.allow_null_move(Depth::new(depth)));
        }
    }

    /// The classical engine skips every futile quiet move.
    #[test]
    fn classical_allows_futility() {
        let facts = MoveFacts {
            hits_king_zone: true,
            ..MoveFacts::default()
        };
        for depth in [1, 2, 3] {
            assert!(ClassicalPolicy.allow_futility(&facts, Depth::new(depth)));
        }
    }

    /// The classical engine reduces by the formula alone.
    #[test]
    fn classical_lmr_adjustment_is_zero() {
        let facts = MoveFacts {
            hits_king_zone: true,
            ..MoveFacts::default()
        };
        for depth in [3, 6, 20] {
            assert_eq!(ClassicalPolicy.lmr_adjustment(&facts, Depth::new(depth)), 0);
        }
    }

    /// The classical engine scores a draw as zero for both sides.
    #[test]
    fn classical_draw_is_zero() {
        for color in [Color::White, Color::Black] {
            assert_eq!(ClassicalPolicy.draw_score(color), Score::DRAW);
        }
    }
}
