//! Test only: the mirror symmetry of the evaluation on random positions (ADR 0033).
//!
//! `Position::mirrored` flips the board top to bottom and swaps the colors, the side to move
//! included, so the mirrored position is the same position seen by the other side. Its score
//! from the side to move must be the same, and every term of one color must be the term of the
//! other color in the original. The tests use initiative weights other than 0, so that the
//! initiative terms of ADR 0055 count, and own attack weights other than the attack weights, so
//! that an own side makes a difference (ADR 0057).

use beast_core::position::Position;
use beast_core::test_support::{config, positions};
use beast_core::types::Color;
use proptest::prelude::*;

use super::tests::initiative;
use super::{ClassicalEval, EvalTrace, Term};
use crate::Evaluator;

/// The evaluation with the test weights and the own side `own_side`.
fn eval(own_side: Option<Color>) -> ClassicalEval {
    let mut eval = ClassicalEval::new(initiative());
    eval.set_own_side(own_side);
    eval
}

/// Every term of each color of `trace` is the same term of the other color in `mirror`.
fn swaps_colors(
    trace: &EvalTrace,
    mirror: &EvalTrace,
    pos: &Position,
) -> Result<(), TestCaseError> {
    for term in Term::ALL {
        for color in [Color::White, Color::Black] {
            prop_assert_eq!(
                trace.get(term, color),
                mirror.get(term, !color),
                "{:?} {:?} in {:?}",
                term,
                color,
                pos
            );
        }
    }
    Ok(())
}

/// The positions of the tests: random games, each with its mirror.
fn pairs() -> impl Strategy<Value = (Position, Position)> {
    positions().prop_map(|pos| {
        let mirrored = pos.mirrored();
        (pos, mirrored)
    })
}

proptest! {
    #![proptest_config(config())]

    /// A position and its mirror have the same score from the side to move, under the default
    /// weights and under the test weights.
    #[test]
    fn mirrored_score_is_equal((pos, mirrored) in pairs()) {
        for mut eval in [ClassicalEval::default(), eval(None)] {
            prop_assert_eq!(eval.evaluate(&pos), eval.evaluate(&mirrored), "{:?}", pos);
        }
    }

    /// Every term of each color, the initiative terms included, equals the same term of the
    /// other color in the mirror.
    #[test]
    fn mirrored_terms_swap_colors((pos, mirrored) in pairs()) {
        let eval = eval(None);
        let (_, trace) = eval.evaluate_traced(&pos);
        let (_, mirror) = eval.evaluate_traced(&mirrored);
        swaps_colors(&trace, &mirror, &pos)?;
    }

    /// With an own side the evaluation is no longer symmetric between the colors, but it is
    /// between a position and its mirror with the own side swapped too.
    #[test]
    fn mirrored_own_side_swaps_colors((pos, mirrored) in pairs()) {
        for side in [Color::White, Color::Black] {
            let (score, trace) = eval(Some(side)).evaluate_traced(&pos);
            let (mirror_score, mirror) = eval(Some(!side)).evaluate_traced(&mirrored);
            prop_assert_eq!(score, mirror_score, "{:?} in {:?}", side, pos);
            swaps_colors(&trace, &mirror, &pos)?;
        }
    }

    /// With the default weights, whose own attack weights are the attack weights, an own side
    /// gives the symmetric evaluation.
    #[test]
    fn equal_own_weights_are_symmetric(pos in positions()) {
        let symmetric = ClassicalEval::default().evaluate_traced(&pos);
        for side in [Color::White, Color::Black] {
            let mut eval = ClassicalEval::default();
            eval.set_own_side(Some(side));
            prop_assert_eq!(&eval.evaluate_traced(&pos), &symmetric, "{:?} in {:?}", side, pos);
        }
    }

    /// The score is the trace blended at the phase of the position, and the same position always
    /// gets the same score.
    #[test]
    fn score_follows_the_trace(pos in positions()) {
        let mut eval = eval(Some(pos.side_to_move()));
        let (score, trace) = eval.evaluate_traced(&pos);
        prop_assert_eq!(score, trace.score(pos.side_to_move(), pos.game_phase()));
        prop_assert_eq!(eval.evaluate(&pos), score);
        prop_assert!(!score.is_mate());
    }
}
