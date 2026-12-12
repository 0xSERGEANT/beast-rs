//! Test only: the mirror symmetry of the evaluation on random positions (ADR 0033).
//!
//! `Position::mirrored` flips the board top to bottom and swaps the colors, the side to move
//! included, so the mirrored position is the same position seen by the other side. Its score
//! from the side to move must be the same, and every term of one color must be the term of the
//! other color in the original.

use beast_core::position::Position;
use beast_core::test_support::{config, positions};
use beast_core::types::Color;
use proptest::prelude::*;

use super::{ClassicalEval, Term};
use crate::Evaluator;

/// The positions of the tests: random games, each with its mirror.
fn pairs() -> impl Strategy<Value = (Position, Position)> {
    positions().prop_map(|pos| {
        let mirrored = pos.mirrored();
        (pos, mirrored)
    })
}

proptest! {
    #![proptest_config(config())]

    /// A position and its mirror have the same score from the side to move.
    #[test]
    fn mirrored_score_is_equal((pos, mirrored) in pairs()) {
        let mut eval = ClassicalEval::default();
        prop_assert_eq!(eval.evaluate(&pos), eval.evaluate(&mirrored), "{:?}", pos);
    }

    /// Every term of each color equals the same term of the other color in the mirror.
    #[test]
    fn mirrored_terms_swap_colors((pos, mirrored) in pairs()) {
        let eval = ClassicalEval::default();
        let (_, trace) = eval.evaluate_traced(&pos);
        let (_, mirror) = eval.evaluate_traced(&mirrored);
        for term in Term::ALL {
            for color in [Color::White, Color::Black] {
                prop_assert_eq!(
                    trace.get(term, color),
                    mirror.get(term, !color),
                    "{:?} {:?} in {:?}", term, color, pos
                );
            }
        }
    }

    /// The score is the trace blended at the phase of the position, and the same position always
    /// gets the same score.
    #[test]
    fn score_follows_the_trace(pos in positions()) {
        let mut eval = ClassicalEval::default();
        let (score, trace) = eval.evaluate_traced(&pos);
        prop_assert_eq!(score, trace.score(pos.side_to_move(), pos.game_phase()));
        prop_assert_eq!(eval.evaluate(&pos), score);
        prop_assert!(!score.is_mate());
    }
}
