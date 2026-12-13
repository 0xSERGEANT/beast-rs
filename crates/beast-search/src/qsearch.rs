//! The quiescence search (ADR 0038): below the depth of the main search, captures until the
//! position is quiet, so that no leaf is scored in the middle of an exchange, and every evasion
//! when in check.

use std::cmp::Reverse;

use beast_core::position::{Captures, Position};
use beast_core::types::{Move, MoveList, Ply, Score};
use beast_eval::Evaluator;

use crate::ordering::{MovePicker, mvv_lva};
use crate::pvs::{INFINITY, Search};
use crate::{MoveFacts, SearchPolicy};

impl<E: Evaluator, P: SearchPolicy> Search<'_, E, P> {
    /// The score of `pos` within `alpha` and `beta`, `ply` plies from the root, by captures alone,
    /// or by every evasion in check. Fail-soft, without the transposition table or draws.
    /// Meaningless once [`Search::stopped`] is set.
    pub(crate) fn qsearch(
        &mut self,
        pos: &mut Position,
        ply: Ply,
        alpha: Score,
        beta: Score,
    ) -> Score {
        if ply == Ply::MAX {
            return self.eval.evaluate(pos);
        }
        if pos.in_check() {
            return self.evasions(pos, ply, alpha, beta);
        }
        // Stand pat: the side to move need not capture, so the evaluation bounds the score below.
        let stand = self.eval.evaluate(pos);
        if stand >= beta {
            return stand;
        }
        let mut alpha = alpha.max(stand);
        let mut best = stand;
        let mut captures = MoveList::new();
        pos.generate::<Captures>(&mut captures);
        let mut captures: Vec<Move> = captures.iter().collect();
        captures.sort_by_key(|&mv| Reverse(mvv_lva(pos, mv)));
        for mv in captures {
            let threshold = self.policy.qsearch_see_threshold(&MoveFacts::new(pos, mv));
            if !pos.see_ge(mv, threshold) {
                continue;
            }
            let Some(score) = self.quiet_child(pos, mv, ply, alpha, beta) else {
                return Score::DRAW;
            };
            best = best.max(score);
            if score > alpha {
                alpha = score;
                if alpha >= beta {
                    break;
                }
            }
        }
        best
    }

    /// The score of `pos`, in check, by every evasion in the order of a [`MovePicker`]; mated
    /// when there is none.
    fn evasions(&mut self, pos: &mut Position, ply: Ply, alpha: Score, beta: Score) -> Score {
        let mut picker = MovePicker::new(pos, None, [None, None]);
        let mut alpha = alpha;
        let mut best = -INFINITY;
        let mut any = false;
        while let Some(mv) = picker.next(pos, &self.tables.history) {
            any = true;
            let Some(score) = self.quiet_child(pos, mv, ply, alpha, beta) else {
                return Score::DRAW;
            };
            best = best.max(score);
            if score > alpha {
                alpha = score;
                if alpha >= beta {
                    break;
                }
            }
        }
        if any { best } else { -Score::mate_in(ply) }
    }

    /// The score of `mv` from the side that plays it, by the quiescence search of the position
    /// after it; `None` when a limit stops the search.
    fn quiet_child(
        &mut self,
        pos: &mut Position,
        mv: Move,
        ply: Ply,
        alpha: Score,
        beta: Score,
    ) -> Option<Score> {
        if !self.enter() {
            return None;
        }
        // Invariant: `qsearch` stops at `Ply::MAX`, so a child of a searched node has a ply.
        let next = ply.next().expect("a searched node is below Ply::MAX");
        pos.make_move(mv);
        let score = -self.qsearch(pos, next, -beta, -alpha);
        pos.unmake_move();
        (!self.stopped).then_some(score)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;
    use crate::pvs::Budget;
    use crate::tables::Tables;
    use crate::testing::{MaterialEval, RecordingPolicy, position};

    /// The quiescence score of `fen` within `alpha` and `beta` under `policy`, and the nodes the
    /// quiescence search visited.
    fn quiesce(fen: &str, policy: &RecordingPolicy, alpha: Score, beta: Score) -> (Score, u64) {
        let mut eval = MaterialEval;
        let mut tables = Tables::new(0);
        let stop = AtomicBool::new(false);
        let mut pos = position(fen);
        let root = pos.side_to_move();
        let mut search = Search::new(
            &mut eval,
            policy,
            &mut tables,
            root,
            Budget::new(None, None, &stop),
        );
        let score = search.qsearch(&mut pos, Ply::ZERO, alpha, beta);
        assert_eq!(
            pos,
            position(fen),
            "the quiescence search restores the position"
        );
        (score, search.nodes() - 1)
    }

    /// The quiescence score of `fen` in the full window with the classical policy.
    fn full(fen: &str) -> Score {
        quiesce(fen, &RecordingPolicy::new(Score::DRAW), -INFINITY, INFINITY).0
    }

    /// Without a capture, the score is the static evaluation.
    #[test]
    fn stands_pat_when_quiet() {
        assert_eq!(full("4k3/p7/8/8/8/8/P7/R3K3 w - - 0 1"), Score::cp(500));
    }

    /// A stand pat at beta ends the node before any capture.
    #[test]
    fn stand_pat_fails_high() {
        let policy = RecordingPolicy::new(Score::DRAW);
        let fen = "4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1";
        let (score, nodes) = quiesce(fen, &policy, -INFINITY, Score::cp(-500));
        assert_eq!((score, nodes), (Score::cp(-400), 0));
        assert_eq!(*policy.threshold_calls.borrow(), Vec::new());
    }

    /// A free piece is taken, and a capture that loses material by SEE is skipped: the queen does
    /// not take the pawn the other pawn defends.
    #[test]
    fn takes_free_and_skips_losing_captures() {
        assert_eq!(full("4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1"), Score::cp(500));
        let policy = RecordingPolicy::new(Score::DRAW);
        let (score, nodes) = quiesce(
            "4k3/8/2p5/3p4/8/8/8/3QK3 w - - 0 1",
            &policy,
            -INFINITY,
            INFINITY,
        );
        assert_eq!((score, nodes), (Score::cp(700), 0));
        let facts = policy.threshold_calls.borrow();
        assert_eq!(facts.len(), 1);
        assert!(
            facts[0].is_capture && !facts[0].see_non_negative,
            "{facts:?}"
        );
    }

    /// The threshold comes from the policy: above the gain, a free capture is skipped; far below
    /// zero, a losing capture is searched, and the stand pat still keeps its score.
    #[test]
    fn threshold_from_the_policy() {
        let strict = RecordingPolicy::with_threshold(Score::DRAW, 1_000);
        let fen = "4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1";
        assert_eq!(
            quiesce(fen, &strict, -INFINITY, INFINITY),
            (Score::cp(-400), 0)
        );
        let loose = RecordingPolicy::with_threshold(Score::DRAW, -1_000);
        let (score, nodes) = quiesce(
            "4k3/8/2p5/3p4/8/8/8/3QK3 w - - 0 1",
            &loose,
            -INFINITY,
            INFINITY,
        );
        assert_eq!(score, Score::cp(700));
        assert!(
            nodes >= 2,
            "the queen takes and the pawn takes back: {nodes}"
        );
    }

    /// In check there is no stand pat: every evasion is searched, even above beta, and a position
    /// without one is mate at its ply.
    #[test]
    fn evasions_in_check() {
        // The queen checks the king, which takes her: the stand pat of -900 is at beta, but the
        // evasion gives 0.
        let policy = RecordingPolicy::new(Score::DRAW);
        let (score, _) = quiesce(
            "4k3/8/8/8/8/8/3q4/4K3 w - - 0 1",
            &policy,
            -INFINITY,
            Score::cp(-1_000),
        );
        assert_eq!(score, Score::DRAW);
        assert_eq!(
            full("R5k1/5ppp/8/8/8/8/8/6K1 b - - 0 1"),
            -Score::mate_in(Ply::ZERO)
        );
    }
}
