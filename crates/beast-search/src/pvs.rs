//! Principal variation search: negamax with null windows after the first move, draws by the
//! rules at every node but the root, and mates scored by their distance from the root
//! (ADR 0035, ADR 0038).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use beast_core::position::{All, Position};
use beast_core::types::{Color, Depth, Move, MoveList, Ply, Score};
use beast_eval::Evaluator;

use crate::SearchPolicy;
use crate::ordering::MovePicker;
use crate::tables::Tables;
use crate::tt::{Bound, Probe};

/// How often, in nodes, the `stop` flag and the clock are read.
const CHECK_EVERY: u64 = 1024;

/// The halfmove clock at which the fifty-move rule draws.
const FIFTY_MOVES: u16 = 100;

/// A bound beyond every score the search returns: a mate at the root itself.
pub(crate) const INFINITY: Score = Score::mate_in(Ply::ZERO);

/// The limits of one search, checked before every node.
pub(crate) struct Budget<'a> {
    /// The most nodes to visit.
    nodes: Option<u64>,
    /// When to stop.
    deadline: Option<Instant>,
    /// Set from outside to stop.
    stop: &'a AtomicBool,
    /// Whether the limits apply; they do not while depth 1 runs.
    enforced: bool,
}

impl<'a> Budget<'a> {
    /// Limits of `nodes` nodes, a `deadline` and the flag `stop`, enforced from the start.
    pub(crate) const fn new(
        nodes: Option<u64>,
        deadline: Option<Instant>,
        stop: &'a AtomicBool,
    ) -> Self {
        Self {
            nodes,
            deadline,
            stop,
            enforced: true,
        }
    }

    /// Whether a search that has visited `visited` nodes must stop before the next one: at the
    /// node limit, and every [`CHECK_EVERY`] nodes when `stop` is set or the time is over.
    fn exhausted(&self, visited: u64) -> bool {
        self.enforced
            && (self.nodes.is_some_and(|limit| visited >= limit)
                || (visited.is_multiple_of(CHECK_EVERY) && self.stopped_from_outside()))
    }

    /// Whether `stop` is set or the deadline has passed.
    fn stopped_from_outside(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
            || self
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
    }
}

/// The state of one search: the evaluation, policy and tables it uses, the side at the root, the
/// nodes visited, and whether a limit has stopped it.
pub(crate) struct Search<'a, E, P> {
    /// The evaluation of the leaves.
    pub(crate) eval: &'a mut E,
    /// The decisions that a style may change.
    pub(crate) policy: &'a P,
    /// The transposition table, killer moves and history.
    pub(crate) tables: &'a mut Tables,
    /// The side to move at the root, for the draw score.
    root: Color,
    /// The nodes visited: the root and every position reached by a move.
    nodes: u64,
    /// The limits.
    budget: Budget<'a>,
    /// Whether a limit stopped the search; every score after that is meaningless.
    pub(crate) stopped: bool,
}

impl<'a, E: Evaluator, P: SearchPolicy> Search<'a, E, P> {
    /// A search of a root where `root` is to move, which counts as the first node.
    pub(crate) const fn new(
        eval: &'a mut E,
        policy: &'a P,
        tables: &'a mut Tables,
        root: Color,
        budget: Budget<'a>,
    ) -> Self {
        Self {
            eval,
            policy,
            tables,
            root,
            nodes: 1,
            budget,
            stopped: false,
        }
    }

    /// The nodes visited so far.
    pub(crate) const fn nodes(&self) -> u64 {
        self.nodes
    }

    /// Turns the limits on or off.
    pub(crate) const fn enforce_budget(&mut self, enforced: bool) {
        self.budget.enforced = enforced;
    }

    /// Whether a limit is already reached, read before an iteration starts.
    pub(crate) fn out_of_budget(&self) -> bool {
        self.budget.nodes.is_some_and(|limit| self.nodes >= limit)
            || self.budget.stopped_from_outside()
    }

    /// Searches every root move to `depth`, the moves in `order` first to last, and moves the
    /// best to the front of `order`. The score and principal variation; `None` when a limit
    /// stopped the iteration.
    pub(crate) fn root(
        &mut self,
        pos: &mut Position,
        order: &mut [Move],
        depth: Depth,
    ) -> Option<(Score, Vec<Move>)> {
        let mut alpha = -INFINITY;
        let mut best = None;
        let mut line = Vec::new();
        for (index, &mv) in order.iter().enumerate() {
            let score = self.child(
                pos,
                mv,
                depth,
                Ply::ZERO,
                alpha,
                INFINITY,
                index == 0,
                &mut line,
            )?;
            if best.is_none() || score > alpha {
                alpha = score;
                let mut pv = vec![mv];
                pv.extend_from_slice(&line);
                best = Some((index, pv));
            }
        }
        // Invariant: the root has at least one move, and the first always becomes the best.
        let (index, pv) = best.expect("the root has a move");
        order[..=index].rotate_right(1);
        Some((alpha, pv))
    }

    /// The score of `pos` within `alpha` and `beta` at `depth` remaining and `ply` from the
    /// root, and its principal variation in `line`. Fail-soft: the score may lie outside the
    /// window. Outside the principal variation, an entry of the transposition table searched at
    /// least as deep ends the node when its bound settles the window. Meaningless once
    /// [`Search::stopped`] is set.
    fn pvs(
        &mut self,
        pos: &mut Position,
        depth: Depth,
        ply: Ply,
        alpha: Score,
        beta: Score,
        line: &mut Vec<Move>,
    ) -> Score {
        line.clear();
        if is_draw(pos, ply) {
            return self.draw(pos);
        }
        if depth <= Depth::ZERO || ply == Ply::MAX {
            return self.qsearch(pos, ply, alpha, beta);
        }
        let key = pos.key();
        let entry = self.tables.tt.probe(key, ply);
        let null_window = beta.get() - alpha.get() == 1;
        if let Some(entry) = entry
            && null_window
            && settles(&entry, depth, alpha, beta)
        {
            return entry.score;
        }
        let us = pos.side_to_move();
        let mut picker = MovePicker::new(
            pos,
            entry.and_then(|entry| entry.mv),
            self.tables.killers.get(ply),
        );
        let original = alpha;
        let mut alpha = alpha;
        let mut best = -INFINITY;
        let mut best_move = None;
        let mut quiets = MoveList::new();
        let mut child = Vec::new();
        let mut first = true;
        while let Some(mv) = picker.next(pos, &self.tables.history) {
            let quiet = !pos.is_capture_stage(mv);
            let Some(score) = self.child(pos, mv, depth, ply, alpha, beta, first, &mut child)
            else {
                // A limit stopped the search: nothing is stored, and the score is never used.
                return Score::DRAW;
            };
            first = false;
            best = best.max(score);
            if score > alpha {
                alpha = score;
                best_move = Some(mv);
                line.clear();
                line.push(mv);
                line.extend_from_slice(&child);
                if alpha >= beta {
                    if quiet {
                        self.reward(us, mv, &quiets, depth, ply);
                    }
                    break;
                }
            }
            if quiet {
                quiets.push(mv);
            }
        }
        if first {
            return self.terminal(pos, ply);
        }
        let bound = bound_of(best, original, beta);
        self.tables
            .tt
            .store(key, ply, best_move, best, depth, bound);
        best
    }

    /// Records the quiet move `mv` of `us` that caused a cutoff at `depth` and `ply`: it becomes
    /// a killer move and gains history, and the quiet moves searched before it lose history.
    fn reward(&mut self, us: Color, mv: Move, before: &MoveList, depth: Depth, ply: Ply) {
        self.tables.killers.record(ply, mv);
        self.tables.history.reward(us, mv, depth);
        for earlier in before.iter() {
            self.tables.history.penalize(us, earlier, depth);
        }
    }

    /// The score of `mv` from the side that plays it, searched to one less than `depth`: the
    /// full window for the first move, a null window above `alpha` for the others with a full
    /// search again when it fails high inside the window. Its principal variation goes in
    /// `line`. `None` when a limit stops the search.
    #[expect(
        clippy::too_many_arguments,
        reason = "the window, the depth and the line are the state of one recursive call"
    )]
    fn child(
        &mut self,
        pos: &mut Position,
        mv: Move,
        depth: Depth,
        ply: Ply,
        alpha: Score,
        beta: Score,
        first: bool,
        line: &mut Vec<Move>,
    ) -> Option<Score> {
        if !self.enter() {
            return None;
        }
        // Invariant: `pvs` stops at `Ply::MAX`, so a child of a searched node has a ply.
        let next = ply.next().expect("a searched node is below Ply::MAX");
        let depth = depth - Depth::ONE;
        pos.make_move(mv);
        let score = if first {
            -self.pvs(pos, depth, next, -beta, -alpha, line)
        } else {
            let null = -self.pvs(pos, depth, next, -above(alpha), -alpha, line);
            if null > alpha && null < beta && !self.stopped {
                -self.pvs(pos, depth, next, -beta, -alpha, line)
            } else {
                null
            }
        };
        pos.unmake_move();
        if self.stopped {
            return None;
        }
        Some(score)
    }

    /// Counts the next node, unless a limit stops the search before it: then sets
    /// [`Search::stopped`] and returns `false`.
    pub(crate) fn enter(&mut self) -> bool {
        if self.stopped || self.budget.exhausted(self.nodes) {
            self.stopped = true;
            return false;
        }
        self.nodes += 1;
        true
    }

    /// The draw score of the policy for the root side, from the side to move in `pos`.
    pub(crate) fn draw(&self, pos: &Position) -> Score {
        let draw = self.policy.draw_score(self.root);
        if pos.side_to_move() == self.root {
            draw
        } else {
            -draw
        }
    }

    /// The score of `pos`, `ply` plies from the root, when it has no legal move: mated in check,
    /// a draw by stalemate otherwise.
    pub(crate) fn terminal(&self, pos: &Position, ply: Ply) -> Score {
        if pos.in_check() {
            -Score::mate_in(ply)
        } else {
            self.draw(pos)
        }
    }
}

/// Whether `pos`, `ply` plies from the root, is a draw by the rules (ADR 0038): a repetition
/// (ADR 0016), insufficient material, or the fifty-move rule, unless the side to move is mated on
/// the hundredth half-move.
pub(crate) fn is_draw(pos: &Position, ply: Ply) -> bool {
    pos.is_repetition(ply)
        || pos.has_insufficient_material()
        || (pos.halfmove_clock() >= FIFTY_MOVES && !is_mated(pos))
}

/// Whether the table entry `entry` gives the score of a search to `depth` within `alpha` and
/// `beta`: it was searched at least as deep, and it is exact or its bound lies beyond the window.
fn settles(entry: &Probe, depth: Depth, alpha: Score, beta: Score) -> bool {
    entry.depth >= depth
        && match entry.bound {
            Bound::Exact => true,
            Bound::Lower => entry.score >= beta,
            Bound::Upper => entry.score <= alpha,
        }
}

/// How the fail-soft score `best` of a search within `alpha` and `beta` bounds the true score.
fn bound_of(best: Score, alpha: Score, beta: Score) -> Bound {
    if best >= beta {
        Bound::Lower
    } else if best > alpha {
        Bound::Exact
    } else {
        Bound::Upper
    }
}

/// Whether the side to move in `pos` is checkmated.
fn is_mated(pos: &Position) -> bool {
    if !pos.in_check() {
        return false;
    }
    let mut moves = MoveList::new();
    pos.generate::<All>(&mut moves);
    moves.is_empty()
}

/// The score one above `score`, the upper bound of a null window above it.
pub(crate) fn above(score: Score) -> Score {
    Score::from_raw(score.get() + 1).unwrap_or(score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClassicalPolicy;
    use crate::testing::{MaterialEval, RecordingPolicy, position};

    /// `plies` as a `Ply`.
    fn ply(plies: u16) -> Ply {
        Ply::new(plies).unwrap_or(Ply::MAX)
    }

    /// The fifty-move rule draws at the hundredth half-move, unless that move mates.
    #[test]
    fn fifty_move_rule() {
        assert!(!is_draw(
            &position("4k3/8/8/8/8/8/8/R3K3 w - - 99 80"),
            ply(1)
        ));
        assert!(is_draw(
            &position("4k3/8/8/8/8/8/8/R3K3 w - - 100 80"),
            ply(1)
        ));
        let mated = position("R5k1/5ppp/8/8/8/8/8/6K1 b - - 100 80");
        assert!(is_mated(&mated));
        assert!(!is_draw(&mated, ply(1)));
        let checked = position("R5k1/6pp/8/8/8/8/8/6K1 b - - 100 80");
        assert!(!is_mated(&checked));
        assert!(is_draw(&checked, ply(1)));
    }

    /// Insufficient material and a repetition in the tree are draws.
    #[test]
    fn material_and_repetition() {
        assert!(is_draw(&position("8/8/8/8/8/1k6/1N6/K7 w - - 0 1"), ply(1)));
        assert!(!is_draw(
            &position("8/8/8/8/8/1k6/1R6/K7 b - - 0 1"),
            ply(1)
        ));
        let mut pos = Position::startpos();
        for uci in ["g1f3", "g8f6", "f3g1", "f6g8", "g1f3"] {
            let mv = pos
                .parse_uci_move(uci)
                .unwrap_or_else(|e| panic!("{uci}: {e}"));
            pos.make_move(mv);
        }
        // The position after 1. Nf3 is back: a draw when the search saw it four plies ago...
        assert!(is_draw(&pos, ply(5)));
        // ...but only one repetition when it was before the root.
        assert!(!is_draw(&pos, ply(0)));
    }

    /// The draw score is the policy's for the root side, negated where the other side moves.
    #[test]
    fn draw_score_follows_the_side_to_move() {
        let policy = RecordingPolicy::new(Score::cp(-20));
        let mut eval = MaterialEval;
        let mut tables = Tables::new(0);
        let stop = AtomicBool::new(false);
        let search = Search::new(
            &mut eval,
            &policy,
            &mut tables,
            Color::White,
            Budget::new(None, None, &stop),
        );
        let white = position("4k3/8/8/8/8/8/8/4K3 w - - 0 1");
        let black = position("4k3/8/8/8/8/8/8/4K3 b - - 0 1");
        assert_eq!(search.draw(&white), Score::cp(-20));
        assert_eq!(search.draw(&black), Score::cp(20));
        assert_eq!(*policy.draw_calls.borrow(), [Color::White, Color::White]);
    }

    /// A quiet move that causes a cutoff becomes a killer and gains `depth²` of history, and the
    /// quiet moves searched before it lose as much.
    #[test]
    fn cutoff_rewards_and_penalizes() {
        let policy = ClassicalPolicy;
        let mut eval = MaterialEval;
        let mut tables = Tables::new(0);
        let stop = AtomicBool::new(false);
        let mut search = Search::new(
            &mut eval,
            &policy,
            &mut tables,
            Color::White,
            Budget::new(None, None, &stop),
        );
        let pos = Position::startpos();
        let parse = |uci| {
            pos.parse_uci_move(uci)
                .unwrap_or_else(|e| panic!("{uci}: {e}"))
        };
        let mut before = MoveList::new();
        before.push(parse("a2a3"));
        before.push(parse("b1c3"));
        search.reward(Color::White, parse("e2e4"), &before, Depth::new(3), ply(2));
        assert_eq!(tables.killers.get(ply(2))[0], Some(parse("e2e4")));
        assert_eq!(tables.history.get(Color::White, parse("e2e4")), 9);
        assert_eq!(tables.history.get(Color::White, parse("a2a3")), -9);
        assert_eq!(tables.history.get(Color::White, parse("b1c3")), -9);
        assert_eq!(tables.history.get(Color::White, parse("d2d4")), 0);
    }

    /// Being mated is scored by the distance from the root, so a nearer mate is worse.
    #[test]
    fn mates_by_distance() {
        let policy = ClassicalPolicy;
        let mut eval = MaterialEval;
        let mut tables = Tables::new(0);
        let stop = AtomicBool::new(false);
        let search = Search::new(
            &mut eval,
            &policy,
            &mut tables,
            Color::White,
            Budget::new(None, None, &stop),
        );
        let mated = position("R5k1/5ppp/8/8/8/8/8/6K1 b - - 0 1");
        assert_eq!(search.terminal(&mated, ply(3)), -Score::mate_in(ply(3)));
        assert!(search.terminal(&mated, ply(1)) < search.terminal(&mated, ply(3)));
        let stalemate = position("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1");
        assert_eq!(search.terminal(&stalemate, ply(2)), Score::DRAW);
    }

    /// The node limit stops before the next node; the flag and the clock are read only every
    /// 1024 nodes; nothing stops while the budget is off.
    #[test]
    fn budget_checks() {
        let clear = AtomicBool::new(false);
        let set = AtomicBool::new(true);
        let limited = Budget::new(Some(10), None, &clear);
        assert!(!limited.exhausted(9));
        assert!(limited.exhausted(10));
        let flagged = Budget::new(None, None, &set);
        assert!(!flagged.exhausted(1023));
        assert!(flagged.exhausted(1024));
        let late = Budget::new(None, Some(Instant::now()), &clear);
        assert!(late.exhausted(2048));
        let mut off = Budget::new(Some(1), None, &set);
        off.enforced = false;
        assert!(!off.exhausted(4096));
    }

    /// The score of `pos` by plain minimax to `depth`, with the same draws and mates as the
    /// search and a quiescence search of the full window at the leaves, and the nodes it visits
    /// outside the quiescence searches.
    fn minimax<E: Evaluator>(
        search: &mut Search<'_, E, ClassicalPolicy>,
        pos: &mut Position,
        depth: i32,
        plies: u16,
        nodes: &mut u64,
    ) -> Score {
        *nodes += 1;
        if plies > 0 && is_draw(pos, ply(plies)) {
            return search.draw(pos);
        }
        if depth == 0 {
            return search.qsearch(pos, ply(plies), -INFINITY, INFINITY);
        }
        let mut moves = MoveList::new();
        pos.generate::<All>(&mut moves);
        if moves.is_empty() {
            return search.terminal(pos, ply(plies));
        }
        let mut best = -INFINITY;
        for mv in moves.iter() {
            pos.make_move(mv);
            best = best.max(-minimax(search, pos, depth - 1, plies + 1, nodes));
            pos.unmake_move();
        }
        best
    }

    /// Material, plus up to ±200 centipawns that depend on the key, so that nearly every leaf has a
    /// score of its own and a bound from a null window differs from the exact score.
    #[derive(Copy, Clone, Debug, Default)]
    struct NoisyEval;

    /// The material of `MaterialEval` and a deterministic noise of the position.
    impl Evaluator for NoisyEval {
        fn evaluate(&mut self, pos: &Position) -> Score {
            let noise = i32::try_from(pos.key().get() % 401).unwrap_or(0) - 200;
            Score::cp(MaterialEval.evaluate(pos).get() + noise)
        }
    }

    /// The principal variation search scores the root as plain minimax does, and visits fewer
    /// nodes for all its iterations than minimax does for the last one alone; a second search
    /// with the transposition table of the first still does.
    #[test]
    fn agrees_with_minimax() {
        let cases = [
            (
                "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
                2,
            ),
            (
                "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
                3,
            ),
            ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 4),
            ("4k3/8/8/3q4/8/8/8/3RK3 b - - 0 1", 4),
            ("r3k3/1p3p2/8/2n5/4B3/8/1P3P2/R3K3 w - - 0 1", 4),
            ("6k1/5ppp/8/8/8/8/2q2PPP/R5K1 w - - 0 1", 4),
        ];
        for (fen, depth) in cases {
            let mut pos = position(fen);
            let mut eval = NoisyEval;
            let mut tables = Tables::new(0);
            let stop = AtomicBool::new(false);
            let policy = ClassicalPolicy;
            let root = pos.side_to_move();
            let mut reference = Search::new(
                &mut eval,
                &policy,
                &mut tables,
                root,
                Budget::new(None, None, &stop),
            );
            let mut nodes = 0;
            let expected = minimax(&mut reference, &mut pos, depth, 0, &mut nodes);
            // The nodes of the quiescence searches at the leaves, the root of `reference` aside.
            nodes += reference.nodes() - 1;
            let mut searcher = crate::Searcher::new(NoisyEval, ClassicalPolicy, 1);
            let limits = crate::Limits {
                depth: Some(Depth::new(depth)),
                ..crate::Limits::default()
            };
            let result = searcher.search(&mut pos, &limits, &stop, &mut ());
            assert_eq!(result.score, expected, "{fen}");
            assert!(
                result.nodes < nodes,
                "{fen}: {} against {nodes}",
                result.nodes
            );
            // Again with the table of the first search, whose every bound is then used.
            let again = searcher.search(&mut pos, &limits, &stop, &mut ());
            assert_eq!(again.score, expected, "{fen}, with the table filled");
        }
    }

    /// An iteration moves its best root move to the front and keeps the others in order.
    #[test]
    fn root_moves_its_best_to_the_front() {
        let mut pos = position("4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1");
        let mut moves = MoveList::new();
        pos.generate::<All>(&mut moves);
        let mut order: Vec<Move> = moves.iter().collect();
        let capture = pos.parse_uci_move("d1d5").unwrap_or_else(|e| panic!("{e}"));
        let at = order
            .iter()
            .position(|&mv| mv == capture)
            .unwrap_or_else(|| panic!("d1d5"));
        assert!(at > 0, "the capture is not generated first");
        let before = order.clone();
        let mut eval = MaterialEval;
        let mut tables = Tables::new(0);
        let stop = AtomicBool::new(false);
        let policy = ClassicalPolicy;
        let mut search = Search::new(
            &mut eval,
            &policy,
            &mut tables,
            Color::White,
            Budget::new(None, None, &stop),
        );
        let (_, pv) = search
            .root(&mut pos, &mut order, Depth::new(2))
            .unwrap_or_else(|| panic!("no limits"));
        assert_eq!(pv[0], capture);
        assert_eq!(order[0], capture);
        let rest: Vec<Move> = before.into_iter().filter(|&mv| mv != capture).collect();
        assert_eq!(order[1..], rest[..]);
    }

    /// An entry ends a node only when searched deep enough and its bound lies beyond the window;
    /// the bound of a score is lower above the window, exact inside, upper below.
    #[test]
    fn table_bounds() {
        let entry = |score, bound| Probe {
            mv: None,
            score: Score::cp(score),
            depth: Depth::new(4),
            bound,
        };
        let (alpha, beta) = (Score::cp(10), Score::cp(11));
        let at = |probe: Probe, depth| settles(&probe, Depth::new(depth), alpha, beta);
        assert!(at(entry(0, Bound::Exact), 4));
        assert!(!at(entry(0, Bound::Exact), 5));
        assert!(at(entry(11, Bound::Lower), 3));
        assert!(!at(entry(10, Bound::Lower), 3));
        assert!(at(entry(10, Bound::Upper), 3));
        assert!(!at(entry(11, Bound::Upper), 3));
        assert_eq!(bound_of(Score::cp(11), alpha, beta), Bound::Lower);
        assert_eq!(bound_of(Score::cp(10), alpha, Score::cp(20)), Bound::Upper);
        assert_eq!(bound_of(Score::cp(15), alpha, Score::cp(20)), Bound::Exact);
    }

    /// `above` steps one up, and stays at the top.
    #[test]
    fn null_window_bound() {
        assert_eq!(above(Score::cp(7)), Score::cp(8));
        assert_eq!(above(-INFINITY).get(), -31_999);
        assert_eq!(above(INFINITY), INFINITY);
    }
}
