//! The driver of the search: [`Searcher`], its [`Limits`] and [`SearchResult`], iterative
//! deepening, and the reports to a [`SearchObserver`] after every completed iteration
//! (ADR 0035).

use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use beast_core::position::{All, Position};
use beast_core::types::{Depth, Move, MoveList, Ply, Score};
use beast_eval::Evaluator;

use crate::SearchPolicy;
use crate::pvs::{Budget, Search};
use crate::tables::Tables;

/// The deepest iteration when no depth limit is given.
const MAX_DEPTH: i32 = 100;

/// When the search stops. Every limit is optional; without any, the search runs until the
/// `stop` flag is set or depth 100 is completed. Depth 1 is always completed.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// The deepest iteration to complete.
    pub depth: Option<Depth>,
    /// The most nodes to visit; checked at every node, so the search visits no more.
    pub nodes: Option<u64>,
    /// The longest time to search; checked every 1024 nodes.
    pub move_time: Option<Duration>,
}

/// What a search found: the result of its last completed iteration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    /// The best move; `None` when the root has no legal move.
    pub best: Option<Move>,
    /// The expected reply, the second move of the principal variation.
    pub ponder: Option<Move>,
    /// The score of the root from the side to move.
    pub score: Score,
    /// The depth of the last completed iteration; zero when the root has no legal move.
    pub depth: Depth,
    /// Every node the search visited, the unfinished iteration included.
    pub nodes: u64,
    /// The principal variation, starting with `best`.
    pub pv: Vec<Move>,
}

/// The report of one completed iteration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IterationInfo {
    /// The depth of the iteration.
    pub depth: Depth,
    /// The score of the root from the side to move.
    pub score: Score,
    /// The nodes visited since the search started.
    pub nodes: u64,
    /// The time since the search started.
    pub elapsed: Duration,
    /// The principal variation of the iteration.
    pub pv: Vec<Move>,
}

/// Receives a report after every completed iteration: the UCI layer prints it, the arena
/// collects it.
pub trait SearchObserver {
    /// Called after the iteration `info` is completed.
    fn on_iteration(&mut self, info: &IterationInfo);
}

/// An observer that ignores every report.
impl SearchObserver for () {
    fn on_iteration(&mut self, _: &IterationInfo) {}
}

/// The search, generic over the evaluation and the policy (ADR 0003). It keeps its
/// transposition table and history from one search to the next, so the same search after another
/// may differ; [`Searcher::clear`] makes it as new.
#[derive(Clone, Debug)]
pub struct Searcher<E: Evaluator, P: SearchPolicy> {
    /// The evaluation of the leaves.
    eval: E,
    /// The decisions that a style may change.
    policy: P,
    /// The transposition table, killer moves and history.
    tables: Tables,
}

impl<E: Evaluator, P: SearchPolicy> Searcher<E, P> {
    /// A search with the evaluation `eval`, the policy `policy`, and a transposition table of the
    /// largest power of two of 12-byte entries that fits in `tt_size_mb` megabytes, and at least
    /// one (ADR 0036).
    #[must_use]
    pub fn new(eval: E, policy: P, tt_size_mb: usize) -> Self {
        Self {
            eval,
            policy,
            tables: Tables::new(tt_size_mb),
        }
    }

    /// The evaluation, to change between searches; the engine tells it its own side this way
    /// (ADR 0057). A change that alters scores should come with [`Searcher::clear`], since the
    /// transposition table keeps the scores of the old evaluation.
    pub const fn eval_mut(&mut self) -> &mut E {
        &mut self.eval
    }

    /// Empties the transposition table, the killer moves and the history, as before a new game.
    pub fn clear(&mut self) {
        self.tables.clear();
    }

    /// Searches `pos` within `limits` until a limit is reached or `stop` is set, reporting every
    /// completed iteration to `obs`. `pos` is the same position again when the search returns.
    ///
    /// # Panics
    ///
    /// Never: depth 1 is searched without limits, so there is always a completed iteration.
    pub fn search(
        &mut self,
        pos: &mut Position,
        limits: &Limits,
        stop: &AtomicBool,
        obs: &mut dyn SearchObserver,
    ) -> SearchResult {
        let start = Instant::now();
        let budget = Budget::new(
            limits.nodes,
            limits.move_time.and_then(|time| start.checked_add(time)),
            stop,
        );
        self.tables.new_search();
        let mut search = Search::new(
            &mut self.eval,
            &self.policy,
            &mut self.tables,
            pos.side_to_move(),
            budget,
        );
        let mut moves = MoveList::new();
        pos.generate::<All>(&mut moves);
        if moves.is_empty() {
            return SearchResult {
                best: None,
                ponder: None,
                score: search.terminal(pos, Ply::ZERO),
                depth: Depth::ZERO,
                nodes: search.nodes(),
                pv: Vec::new(),
            };
        }
        let deepest = limits
            .depth
            .map_or(MAX_DEPTH, Depth::get)
            .clamp(1, MAX_DEPTH);
        let mut order: Vec<Move> = moves.iter().collect();
        let mut result = None;
        for depth in 1..=deepest {
            if depth > 1 && search.out_of_budget() {
                break;
            }
            search.enforce_budget(depth > 1);
            let depth = Depth::new(depth);
            let Some((score, pv)) = search.root(pos, &mut order, depth) else {
                break;
            };
            obs.on_iteration(&IterationInfo {
                depth,
                score,
                nodes: search.nodes(),
                elapsed: start.elapsed(),
                pv: pv.clone(),
            });
            result = Some((score, depth, pv));
        }
        // Invariant: depth 1 runs with the budget off, so it always completes, and the root has
        // a legal move, so its principal variation starts with one.
        let (score, depth, pv) = result.expect("depth 1 always completes");
        SearchResult {
            best: pv.first().copied(),
            ponder: pv.get(1).copied(),
            score,
            depth,
            nodes: search.nodes(),
            pv,
        }
    }
}

#[cfg(test)]
mod tests {
    use beast_core::types::{Color, Square};

    use super::*;
    use crate::ClassicalPolicy;
    use crate::testing::{MaterialEval, RecordingPolicy, Reports, position};

    /// A search of `fen` with the material evaluation, the classical policy and `limits`, with
    /// the reports it made.
    fn search(fen: &str, limits: Limits) -> (SearchResult, Reports) {
        let mut searcher = Searcher::new(MaterialEval, ClassicalPolicy, 1);
        let mut pos = position(fen);
        let mut reports = Reports::default();
        let result = searcher.search(&mut pos, &limits, &AtomicBool::new(false), &mut reports);
        assert_eq!(pos, position(fen), "the search restores the position");
        (result, reports)
    }

    /// Limits of `depth` plies.
    fn depth(plies: i32) -> Limits {
        Limits {
            depth: Some(Depth::new(plies)),
            ..Limits::default()
        }
    }

    /// Limits of `nodes` nodes.
    fn nodes(nodes: u64) -> Limits {
        Limits {
            nodes: Some(nodes),
            ..Limits::default()
        }
    }

    /// The start position, for searches whose result does not matter.
    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    /// An evaluation of a fixed score for the side to move.
    struct Fixed(i32);

    /// The fixed score.
    impl Evaluator for Fixed {
        fn evaluate(&mut self, _: &Position) -> Score {
            Score::cp(self.0)
        }
    }

    /// The search evaluates with the evaluation that `eval_mut` changed.
    #[test]
    fn eval_mut_changes_the_evaluation() {
        let mut searcher = Searcher::new(Fixed(10), ClassicalPolicy, 1);
        let mut pos = position(START);
        let stop = AtomicBool::new(false);
        let mut reports = Reports::default();
        let before = searcher.search(&mut pos, &depth(1), &stop, &mut reports);
        assert_eq!(before.score, Score::cp(-10));
        searcher.eval_mut().0 = 40;
        assert_eq!(searcher.eval_mut().0, 40);
        searcher.clear();
        let after = searcher.search(&mut pos, &depth(1), &stop, &mut reports);
        assert_eq!(after.score, Score::cp(-40));
    }

    /// A back-rank mate in one is found and scored as a mate in one ply.
    #[test]
    fn finds_a_mate_in_one() {
        let (result, _) = search("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", depth(3));
        assert_eq!(result.best.map(Move::to_uci).as_deref(), Some("a1a8"));
        let one = Ply::new(1).unwrap_or(Ply::MAX);
        assert_eq!(result.score, Score::mate_in(one));
    }

    /// A root without legal moves has no best move: mated in check, a draw in stalemate.
    #[test]
    fn roots_without_moves() {
        let (mated, reports) = search(
            "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
            depth(4),
        );
        assert_eq!(mated.best, None);
        assert_eq!(mated.score, -Score::mate_in(Ply::ZERO));
        assert_eq!(mated.depth, Depth::ZERO);
        assert_eq!(reports.0, Vec::new());
        let (stalemate, _) = search("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", depth(4));
        assert_eq!(stalemate.best, None);
        assert_eq!(stalemate.score, Score::DRAW);
        assert_eq!(stalemate.pv, Vec::new());
    }

    /// A depth limit is met exactly, with one report per completed iteration, deepening one ply
    /// at a time, and the result is the last report.
    #[test]
    fn depth_limit_and_reports() {
        let (result, reports) = search(START, depth(3));
        assert_eq!(result.depth, Depth::new(3));
        let depths: Vec<i32> = reports.0.iter().map(|info| info.depth.get()).collect();
        assert_eq!(depths, [1, 2, 3]);
        let last = &reports.0[2];
        assert_eq!((last.score, &last.pv), (result.score, &result.pv));
        assert!(reports.0.windows(2).all(|w| w[0].nodes < w[1].nodes));
        assert_eq!(result.best, result.pv.first().copied());
        assert_eq!(result.ponder, result.pv.get(1).copied());
        assert_eq!(result.pv.len(), 3);
    }

    /// A node limit gives the same result twice, visits exactly that many nodes, and a limit of
    /// one node still completes depth 1.
    #[test]
    fn node_limits_are_exact_and_reproducible() {
        let (first, _) = search(START, nodes(5_000));
        let (second, _) = search(START, nodes(5_000));
        assert_eq!(first, second);
        assert_eq!(first.nodes, 5_000);
        assert!(first.depth >= Depth::new(2), "{first:?}");
        let (tiny, reports) = search(START, nodes(1));
        assert_eq!(tiny.depth, Depth::ONE);
        assert_eq!(tiny.nodes, 21, "the root and its 20 moves");
        assert!(tiny.best.is_some());
        assert_eq!(reports.0.len(), 1);
    }

    /// A search with `stop` already set, or no time at all, still completes depth 1 and
    /// nothing more.
    #[test]
    fn stop_and_time_end_after_depth_one() {
        let mut searcher = Searcher::new(MaterialEval, ClassicalPolicy, 1);
        let mut pos = position(START);
        let stopped = searcher.search(&mut pos, &depth(5), &AtomicBool::new(true), &mut ());
        assert_eq!(stopped.depth, Depth::ONE);
        let no_time = Limits {
            move_time: Some(Duration::ZERO),
            ..Limits::default()
        };
        let timed = searcher.search(&mut pos, &no_time, &AtomicBool::new(false), &mut ());
        assert_eq!(timed.depth, Depth::ONE);
        assert!(timed.best.is_some());
    }

    /// The principal variation is a line of legal moves from the root.
    #[test]
    fn principal_variation_is_legal() {
        let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
        let (result, _) = search(fen, depth(3));
        let mut pos = position(fen);
        for &mv in &result.pv {
            assert!(pos.is_legal(mv), "{} in {pos:?}", mv.to_uci());
            pos.make_move(mv);
        }
    }

    /// The tables carry over to the next search, which then visits fewer nodes; `clear` makes
    /// the searcher as new, so it repeats the first search exactly.
    #[test]
    fn tables_carry_over_until_cleared() {
        let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
        let mut searcher = Searcher::new(MaterialEval, ClassicalPolicy, 1);
        let mut pos = position(fen);
        let stop = AtomicBool::new(false);
        let first = searcher.search(&mut pos, &depth(4), &stop, &mut ());
        let second = searcher.search(&mut pos, &depth(4), &stop, &mut ());
        assert!(
            second.nodes < first.nodes,
            "{} then {}",
            first.nodes,
            second.nodes
        );
        // The cutoffs of the first search left killer moves and history.
        let squares = || (0..64).filter_map(Square::from_index);
        let history = squares()
            .flat_map(|from| squares().map(move |to| Move::new(from, to)))
            .filter(|&mv| {
                [Color::White, Color::Black]
                    .into_iter()
                    .any(|color| searcher.tables.history.get(color, mv) != 0)
            })
            .count();
        assert!(history > 0);
        // The table cuts no node of the principal variation short.
        assert_eq!(second.pv.len(), 4, "{second:?}");
        searcher.clear();
        assert_eq!(searcher.search(&mut pos, &depth(4), &stop, &mut ()), first);
    }

    /// A transposition table that holds the tree saves nodes against one of a single entry.
    #[test]
    fn transposition_table_saves_nodes() {
        let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
        let stop = AtomicBool::new(false);
        let nodes = |megabytes| {
            let mut searcher = Searcher::new(MaterialEval, ClassicalPolicy, megabytes);
            searcher
                .search(&mut position(fen), &depth(5), &stop, &mut ())
                .nodes
        };
        let (single, full) = (nodes(0), nodes(4));
        assert!(full < single, "{full} against {single}");
    }

    /// The quiescence search sees past the horizon: at depth 1 the queen does not take a pawn
    /// that another pawn defends.
    #[test]
    fn no_capture_into_a_recapture() {
        let (result, _) = search("4k3/8/2p5/3p4/8/8/8/3QK3 w - - 0 1", depth(1));
        assert_ne!(result.best.map(Move::to_uci).as_deref(), Some("d1d5"));
        assert_eq!(result.score, Score::cp(700));
    }

    /// The material evaluation wins a hanging queen.
    #[test]
    fn takes_a_hanging_queen() {
        let (result, _) = search("4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1", depth(2));
        assert_eq!(result.best.map(Move::to_uci).as_deref(), Some("d1d5"));
        assert!(result.score > Score::cp(400));
    }

    /// Draws are scored by the policy for the side to move at the root: a position whose every
    /// line ends in a draw by insufficient material gets the draw score of the root side.
    #[test]
    fn draws_use_the_root_side() {
        let mut searcher = Searcher::new(MaterialEval, RecordingPolicy::new(Score::cp(-30)), 1);
        // A knight and a king against a king is insufficient material, so every line is a draw.
        let mut pos = position("8/8/8/8/8/1k6/1N6/K7 b - - 0 1");
        let result = searcher.search(&mut pos, &depth(2), &AtomicBool::new(false), &mut ());
        assert_eq!(result.score, Score::cp(-30));
        let policy = &searcher.policy;
        let calls = policy.draw_calls.borrow();
        assert!(!calls.is_empty());
        assert!(
            calls.iter().all(|&color| color == Color::Black),
            "{calls:?}"
        );
    }
}
