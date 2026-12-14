//! Principal variation search: negamax with null windows after the first move, draws by the
//! rules at every node but the root, mates scored by their distance from the root (ADR 0035,
//! ADR 0038), null-move pruning (ADR 0052), futility pruning (ADR 0053) and late move reductions
//! (ADR 0054).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use beast_core::position::{All, Position};
use beast_core::types::{Color, Depth, Move, MoveList, PieceKind, Ply, Score, SquareSet};
use beast_eval::Evaluator;

use crate::ordering::MovePicker;
use crate::tables::Tables;
use crate::tt::{Bound, Probe};
use crate::{MoveFacts, SearchPolicy};

/// How often, in nodes, the `stop` flag and the clock are read.
const CHECK_EVERY: u64 = 1024;

/// The halfmove clock at which the fifty-move rule draws.
const FIFTY_MOVES: u16 = 100;

/// The least depth left at which a node tries a null move (ADR 0052).
const NULL_MOVE_DEPTH: Depth = Depth::new(3);

/// The margins of futility pruning in centipawns, by the depth left: 1, 2 and 3 plies (ADR 0053).
const FUTILITY_MARGINS: [i32; 3] = [150, 300, 450];

/// The least depth left at which a node reduces its late quiet moves (ADR 0054).
const LMR_DEPTH: Depth = Depth::new(3);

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
                Depth::ZERO,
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
    /// root, and its principal variation in `line`; `after_null` tells that a null move led to
    /// `pos`. Fail-soft: the score may lie outside the window. Outside the principal variation, an
    /// entry of the transposition table searched at least as deep ends the node when its bound
    /// settles the window, and so does a null move that fails high (ADR 0052); near the leaves,
    /// quiet moves that cannot reach alpha are skipped (ADR 0053), and late quiet moves are
    /// searched first to a reduced depth (ADR 0054). Meaningless once [`Search::stopped`] is set.
    #[expect(
        clippy::too_many_arguments,
        reason = "the window, the depth, the line and the last move are the state of one recursive \
                  call"
    )]
    fn pvs(
        &mut self,
        pos: &mut Position,
        depth: Depth,
        ply: Ply,
        alpha: Score,
        beta: Score,
        line: &mut Vec<Move>,
        after_null: bool,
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
        // The static evaluation, computed at most once, by the first pruning that needs it.
        let mut static_eval = None;
        if null_window
            && !after_null
            && !beta.is_mate()
            && may_pass(pos, depth)
            && *static_eval.get_or_insert_with(|| self.eval.evaluate(pos)) >= beta
            && self.policy.allow_null_move(depth)
        {
            let Some(score) = self.null_move(pos, depth, ply, beta) else {
                // A limit stopped the search: the score is never used.
                return Score::DRAW;
            };
            if score >= beta {
                return null_cutoff(score, beta);
            }
        }
        let futile = null_window
            && !pos.in_check()
            && futility_margin(depth).is_some_and(|margin| {
                let eval = *static_eval.get_or_insert_with(|| self.eval.evaluate(pos));
                eval.get() + margin <= alpha.get()
            });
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
        let late = LateMoves {
            depth,
            futile,
            reduces: depth >= LMR_DEPTH && !pos.in_check(),
            pv: !null_window,
        };
        // The moves searched so far; skipped moves do not count.
        let mut searched: usize = 0;
        while let Some(mv) = picker.next(pos, &self.tables.history) {
            let quiet = !pos.is_capture_stage(mv);
            let first = searched == 0;
            let Some(reduction) = self.late_move(pos, mv, late, searched, picker.in_quiet_stage())
            else {
                continue;
            };
            let Some(score) = self.child(
                pos, mv, depth, ply, alpha, beta, first, reduction, &mut child,
            ) else {
                // A limit stopped the search: nothing is stored, and the score is never used.
                return Score::DRAW;
            };
            searched += 1;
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
        if searched == 0 {
            return self.terminal(pos, ply);
        }
        let bound = bound_of(best, original, beta);
        self.tables
            .tt
            .store(key, ply, best_move, best, depth, bound);
        best
    }

    /// The score of passing the turn in `pos`, from the side to move, searched with the null
    /// window just below `beta` to `depth` reduced by 1 + R, R = 3 + depth / 4 (ADR 0052). `None`
    /// when a limit stops the search.
    fn null_move(
        &mut self,
        pos: &mut Position,
        depth: Depth,
        ply: Ply,
        beta: Score,
    ) -> Option<Score> {
        if !self.enter() {
            return None;
        }
        // Invariant: `pvs` stops at `Ply::MAX`, so a child of a searched node has a ply.
        let next = ply.next().expect("a searched node is below Ply::MAX");
        let reduced = null_move_depth(depth);
        let mut line = Vec::new();
        pos.make_null();
        let score = -self.pvs(pos, reduced, next, -beta, above(-beta), &mut line, true);
        pos.unmake_null();
        if self.stopped {
            return None;
        }
        Some(score)
    }

    /// What a node with the rules `late` does with `mv`, after `searched` moves, which came from the
    /// quiet stage of the picker when `quiet_stage` is set: `None` when futility pruning skips it
    /// (ADR 0053), or else the reduction to search it with (ADR 0054). The first move is never
    /// skipped or reduced. The facts of the move are computed only when one of the rules
    /// considers it (ADR 0051).
    fn late_move(
        &self,
        pos: &Position,
        mv: Move,
        late: LateMoves,
        searched: usize,
        quiet_stage: bool,
    ) -> Option<Depth> {
        if searched == 0 {
            return Some(Depth::ZERO);
        }
        let mut facts = None;
        if late.futile && !pos.is_capture_stage(mv) {
            let facts = *facts.get_or_insert_with(|| MoveFacts::new(pos, mv));
            if !facts.gives_check && self.policy.allow_futility(&facts, late.depth) {
                return None;
            }
        }
        if !late.reduces || !quiet_stage {
            return Some(Depth::ZERO);
        }
        let facts = *facts.get_or_insert_with(|| MoveFacts::new(pos, mv));
        if facts.gives_check {
            return Some(Depth::ZERO);
        }
        let adjustment = self.policy.lmr_adjustment(&facts, late.depth);
        Some(late_move_reduction(
            late.depth,
            searched + 1,
            late.pv,
            adjustment,
        ))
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
    /// search again when it fails high inside the window. A move after the first with a
    /// `reduction` above zero is first searched with the null window to that many plies less,
    /// and as above only when it scores above `alpha` (ADR 0054). Its principal variation goes
    /// in `line`. `None` when a limit stops the search.
    #[expect(
        clippy::too_many_arguments,
        reason = "the window, the depth, the reduction and the line are the state of one \
                  recursive call"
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
        reduction: Depth,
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
            -self.pvs(pos, depth, next, -beta, -alpha, line, false)
        } else {
            let reduced = (reduction > Depth::ZERO).then(|| {
                -self.pvs(
                    pos,
                    depth - reduction,
                    next,
                    -above(alpha),
                    -alpha,
                    line,
                    false,
                )
            });
            match reduced {
                Some(score) if score <= alpha || self.stopped => score,
                _ => {
                    let null = -self.pvs(pos, depth, next, -above(alpha), -alpha, line, false);
                    if null > alpha && null < beta && !self.stopped {
                        -self.pvs(pos, depth, next, -beta, -alpha, line, false)
                    } else {
                        null
                    }
                }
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

/// Whether `pos`, with `depth` plies left, meets the rules of null-move pruning that need no
/// evaluation (ADR 0052): enough depth, the side to move not in check, and a piece other than
/// pawns and its king, without which a zugzwang is too likely.
fn may_pass(pos: &Position, depth: Depth) -> bool {
    let us = pos.side_to_move();
    depth >= NULL_MOVE_DEPTH
        && !pos.in_check()
        && [
            PieceKind::Knight,
            PieceKind::Bishop,
            PieceKind::Rook,
            PieceKind::Queen,
        ]
        .into_iter()
        .any(|kind| pos.pieces(us, kind) != SquareSet::EMPTY)
}

/// What a node decides once for its moves after the first (ADR 0053, ADR 0054).
#[derive(Copy, Clone, Debug)]
struct LateMoves {
    /// The depth left at the node.
    depth: Depth,
    /// Whether the static evaluation plus the futility margin is at most alpha.
    futile: bool,
    /// Whether the node has the depth to reduce and is not in check.
    reduces: bool,
    /// Whether the node is of the principal variation.
    pv: bool,
}

/// The late move reduction of the `index`-th move searched at a node with `depth` plies left,
/// counted from 1: ⌊0.75 + ln depth · ln index / 2.25⌋, one less at a node of the principal
/// variation `pv`, plus the `adjustment` of the policy, bounded to [0, depth − 2] (ADR 0054). The
/// formula never comes within 10⁻⁶ of a whole number for a depth and an index up to 255, so the
/// rounding is the same on every machine.
fn late_move_reduction(depth: Depth, index: usize, pv: bool, adjustment: i32) -> Depth {
    let d = f64::from(depth.get());
    // Invariant: a node has at most 218 legal moves, so the index fits in a `u32`.
    let i = f64::from(u32::try_from(index).expect("a move index fits in a u32"));
    let formula = (0.75 + d.ln() * i.ln() / 2.25).floor();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the formula is below 10 for every depth and index a search reaches"
    )]
    let base = formula as i32 - i32::from(pv);
    let plies = base
        .saturating_add(adjustment)
        .clamp(0, (depth.get() - 2).max(0));
    Depth::new(plies)
}

/// The margin of futility pruning with `depth` plies left, `None` above 3 plies (ADR 0053).
fn futility_margin(depth: Depth) -> Option<i32> {
    let index = usize::try_from(depth.get() - 1).ok()?;
    FUTILITY_MARGINS.get(index).copied()
}

/// The depth of the search after a null move at a node with `depth` plies left: one ply for the
/// pass and a reduction of 3 plies plus a quarter of `depth` (ADR 0052).
fn null_move_depth(depth: Depth) -> Depth {
    depth - Depth::ONE - Depth::new(3 + depth.get() / 4)
}

/// The score of a node cut by a null move that scored `score`, at least `beta`: the score, or
/// `beta` when it is a mate, since a pass proves no mate (ADR 0052).
fn null_cutoff(score: Score, beta: Score) -> Score {
    if score.is_mate() { beta } else { score }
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
    use crate::testing::{MaterialEval, NoPruning, RecordingPolicy, position};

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

    /// The search of `fen` to `depth` with the classical evaluation and `policy`.
    fn classical<P: SearchPolicy>(fen: &str, depth: i32, policy: P) -> crate::SearchResult {
        let mut searcher = crate::Searcher::new(beast_eval::ClassicalEval::default(), policy, 1);
        let limits = crate::Limits {
            depth: Some(Depth::new(depth)),
            ..crate::Limits::default()
        };
        searcher.search(
            &mut position(fen),
            &limits,
            &AtomicBool::new(false),
            &mut (),
        )
    }

    /// A policy that refuses every pruning makes the search visit the very nodes, and find the
    /// very scores and moves, of the version before pruning, counted with it (ADR 0051).
    #[test]
    fn no_pruning_is_the_search_before_pruning() {
        let cases = [
            (
                "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
                74_814,
                91,
                "c3d5",
            ),
            (
                "r1bq1rk1/2p1bppp/p1np1n2/1p2p3/4P3/1BP2N1P/PP1P1PP1/RNBQR1K1 b - - 0 9",
                38_994,
                10,
                "a6a5",
            ),
            (
                "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
                104_536,
                24,
                "e2a6",
            ),
        ];
        for (fen, nodes, score, best) in cases {
            let result = classical(fen, 5, NoPruning);
            assert_eq!(result.nodes, nodes, "{fen}");
            assert_eq!(result.score, Score::cp(score), "{fen}");
            assert_eq!(
                result.best.map(Move::to_uci).as_deref(),
                Some(best),
                "{fen}"
            );
            let refused = classical(fen, 5, RecordingPolicy::pruning(false, false, false));
            assert_eq!(refused.nodes, nodes, "{fen}");
        }
    }

    /// Null-move pruning asks the policy, only with at least three plies left, and cuts the tree
    /// when it may.
    #[test]
    fn null_move_asks_the_policy() {
        let fen = "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10";
        let policy = RecordingPolicy::pruning(true, false, false);
        let mut searcher = crate::Searcher::new(beast_eval::ClassicalEval::default(), &policy, 1);
        let limits = crate::Limits {
            depth: Some(Depth::new(5)),
            ..crate::Limits::default()
        };
        let pruned = searcher.search(
            &mut position(fen),
            &limits,
            &AtomicBool::new(false),
            &mut (),
        );
        let calls = policy.null_calls.borrow();
        assert!(!calls.is_empty());
        assert!(
            calls.iter().all(|&depth| depth >= Depth::new(3)),
            "{calls:?}"
        );
        assert!(pruned.nodes < 74_814, "{}", pruned.nodes);
    }

    /// The tree of the search with null-move pruning and no other pruning, to depth 6: its nodes,
    /// score and move, recorded when the heuristic was added, change with any of its rules.
    #[test]
    fn null_move_tree() {
        let cases = [
            (
                "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
                63_650,
                104,
                "c3d5",
            ),
            (
                "r1bq1rk1/2p1bppp/p1np1n2/1p2p3/4P3/1BP2N1P/PP1P1PP1/RNBQR1K1 b - - 0 9",
                77_513,
                8,
                "c8b7",
            ),
            (
                "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
                249_871,
                24,
                "e2a6",
            ),
        ];
        for (fen, nodes, score, best) in cases {
            let result = classical(fen, 6, RecordingPolicy::pruning(true, false, false));
            assert_eq!(
                (result.nodes, result.score, result.best.map(Move::to_uci)),
                (nodes, Score::cp(score), Some(best.to_owned())),
                "{fen}"
            );
        }
    }

    /// The tree of the search with futility pruning and no other pruning, to depth 6: its nodes,
    /// score and move, recorded when the heuristic was added, change with any of its rules.
    #[test]
    fn futility_tree() {
        let cases = [
            (
                "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
                71_520,
                104,
                "c3d5",
            ),
            (
                "r1bq1rk1/2p1bppp/p1np1n2/1p2p3/4P3/1BP2N1P/PP1P1PP1/RNBQR1K1 b - - 0 9",
                84_716,
                8,
                "c8b7",
            ),
            (
                "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
                133_429,
                24,
                "e2a6",
            ),
        ];
        for (fen, nodes, score, best) in cases {
            let result = classical(fen, 6, RecordingPolicy::pruning(false, true, false));
            assert_eq!(
                (result.nodes, result.score, result.best.map(Move::to_uci)),
                (nodes, Score::cp(score), Some(best.to_owned())),
                "{fen}"
            );
        }
    }

    /// Futility pruning asks the policy only about quiet moves without check, with one to three
    /// plies left, and only after the first move of the node.
    #[test]
    fn futility_asks_about_quiet_moves() {
        let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
        let policy = RecordingPolicy::pruning(false, true, false);
        classical(fen, 5, &policy);
        let calls = policy.futility_calls.borrow();
        assert!(!calls.is_empty());
        for depth in 1..=3 {
            assert!(
                calls.iter().any(|&(_, d)| d == Depth::new(depth)),
                "{depth}"
            );
        }
        for &(facts, depth) in calls.iter() {
            assert!(!facts.is_capture && !facts.gives_check, "{facts:?}");
            assert!((1..=3).contains(&depth.get()), "{depth:?}");
        }
    }

    /// An evaluation by which White is always five hundred centipawns behind, so that every
    /// White node near the leaves is futile and no first move fails high.
    #[derive(Copy, Clone, Debug, Default)]
    struct WhiteBehind;

    /// Minus five hundred for White, five hundred for Black.
    impl Evaluator for WhiteBehind {
        fn evaluate(&mut self, pos: &Position) -> Score {
            match pos.side_to_move() {
                Color::White => Score::cp(-500),
                Color::Black => Score::cp(500),
            }
        }
    }

    /// The search of one node of `pos` within `alpha` and `beta` at `depth`, with the evaluation
    /// [`WhiteBehind`] and `policy`: its score, the nodes it visited, and the depth of every
    /// question to `allow_futility`.
    fn futile_node(
        pos: &str,
        depth: i32,
        alpha: i32,
        beta: i32,
        policy: &RecordingPolicy,
    ) -> (Score, u64, Vec<Depth>) {
        let mut pos = position(pos);
        let mut eval = WhiteBehind;
        let mut tables = Tables::new(0);
        let stop = AtomicBool::new(false);
        let mut search = Search::new(
            &mut eval,
            policy,
            &mut tables,
            Color::White,
            Budget::new(None, None, &stop),
        );
        let mut line = Vec::new();
        let score = search.pvs(
            &mut pos,
            Depth::new(depth),
            ply(1),
            Score::cp(alpha),
            Score::cp(beta),
            &mut line,
            false,
        );
        let depths = policy
            .futility_calls
            .borrow()
            .iter()
            .map(|&(_, d)| d)
            .collect();
        (score, search.nodes(), depths)
    }

    /// At a futile node the first move is searched and every other quiet move is skipped; the
    /// node returns the best score of the moves it searched. A policy that refuses searches them
    /// all.
    #[test]
    fn futile_node_searches_its_first_move() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        let allowed = RecordingPolicy::pruning(false, true, false);
        let (score, nodes, depths) = futile_node(start, 1, 0, 1, &allowed);
        assert_eq!(score, Score::cp(-500));
        assert_eq!(nodes, 2);
        assert_eq!(depths, vec![Depth::new(1); 19]);
        let refused = RecordingPolicy::pruning(false, false, false);
        let (score, nodes, depths) = futile_node(start, 1, 0, 1, &refused);
        assert_eq!(score, Score::cp(-500));
        assert_eq!(nodes, 21);
        assert_eq!(depths.len(), 19);
    }

    /// The margins of one, two and three plies: a node is futile when the evaluation plus the
    /// margin is at most alpha, and not otherwise; never with four plies left, in the principal
    /// variation, or in check.
    #[test]
    fn futility_margins() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        let at_root = |depth: i32, alpha: i32, beta: i32| {
            let policy = RecordingPolicy::pruning(false, true, false);
            let (_, _, depths) = futile_node(start, depth, alpha, beta, &policy);
            depths.iter().filter(|&&d| d == Depth::new(depth)).count()
        };
        for (depth, margin) in [(1, 150), (2, 300), (3, 450)] {
            let alpha = margin - 500;
            assert_eq!(at_root(depth, alpha, alpha + 1), 19, "{depth}");
            assert_eq!(at_root(depth, alpha - 1, alpha), 0, "{depth}");
        }
        assert_eq!(at_root(4, 500, 501), 0);
        assert_eq!(at_root(1, -100, 100), 0);
        assert_eq!(futility_margin(Depth::new(4)), None);
        assert_eq!(futility_margin(Depth::new(0)), None);
        // In check from the rook on a1, White has only quiet evasions.
        let policy = RecordingPolicy::pruning(false, true, false);
        let (_, _, depths) = futile_node("4k3/8/8/8/8/8/3PPP2/r3K3 w - - 0 1", 1, 0, 1, &policy);
        assert_eq!(depths, Vec::<Depth>::new());
    }

    /// A quiet move that gives check is never skipped: the rook check is searched, and the
    /// policy is asked about every other quiet move but the first.
    #[test]
    fn futility_keeps_checks() {
        let fen = "4k3/8/8/8/8/8/8/R3K3 w - - 0 1";
        let pos = position(fen);
        let mut moves = MoveList::new();
        pos.generate::<All>(&mut moves);
        let checks = moves.iter().filter(|&mv| pos.gives_check(mv)).count();
        assert_eq!(checks, 1);
        let policy = RecordingPolicy::pruning(false, true, false);
        let (_, nodes, depths) = futile_node(fen, 1, 0, 1, &policy);
        assert_eq!(depths.len(), moves.len() - 2);
        // The node, its first move, the check, and the first evasion of Black, which fails high.
        assert_eq!(nodes, 4);
    }

    /// A skipped move is not searched, so when a later move fails high it loses no history: only
    /// the first move, searched before the mate, is penalized, and the mate is rewarded.
    #[test]
    fn skipped_moves_keep_their_history() {
        let mut pos = position("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1");
        let mate = pos.parse_uci_move("a1a8").unwrap_or_else(|e| panic!("{e}"));
        let policy = RecordingPolicy::pruning(false, true, false);
        let mut eval = WhiteBehind;
        let mut tables = Tables::new(0);
        let stop = AtomicBool::new(false);
        let mut search = Search::new(
            &mut eval,
            &policy,
            &mut tables,
            Color::White,
            Budget::new(None, None, &stop),
        );
        let mut line = Vec::new();
        let score = search.pvs(
            &mut pos,
            Depth::new(1),
            ply(1),
            Score::cp(0),
            Score::cp(1),
            &mut line,
            false,
        );
        assert!(score.is_mate(), "{score:?}");
        assert!(!policy.futility_calls.borrow().is_empty());
        let mut moves = MoveList::new();
        pos.generate::<All>(&mut moves);
        let penalized = moves
            .iter()
            .filter(|&mv| tables.history.get(Color::White, mv) < 0)
            .count();
        assert_eq!(penalized, 1);
        assert_eq!(tables.history.get(Color::White, mate), 1);
    }

    /// The tree of the search with late move reductions and no pruning, to depth 6, with the
    /// adjustment of the policy at 0 and at 1: its nodes, score and move, recorded when the
    /// heuristic was added, change with any of its rules.
    #[test]
    fn lmr_tree() {
        let cases = [
            (
                "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
                [(83_864, 104), (74_811, 104)],
                "c3d5",
            ),
            (
                "r1bq1rk1/2p1bppp/p1np1n2/1p2p3/4P3/1BP2N1P/PP1P1PP1/RNBQR1K1 b - - 0 9",
                [(39_038, 7), (24_981, 9)],
                "c6a5",
            ),
            (
                "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
                [(152_179, 24), (140_389, 24)],
                "e2a6",
            ),
        ];
        for (fen, by_adjustment, best) in cases {
            for (adjustment, (nodes, score)) in [0, 1].into_iter().zip(by_adjustment) {
                let mut policy = RecordingPolicy::pruning(false, false, true);
                policy.lmr = adjustment;
                let result = classical(fen, 6, policy);
                assert_eq!(
                    (result.nodes, result.score, result.best.map(Move::to_uci)),
                    (nodes, Score::cp(score), Some(best.to_owned())),
                    "{fen}, {adjustment}"
                );
            }
        }
    }

    /// The reductions ask the policy only about quiet moves without check, with at least three
    /// plies left.
    #[test]
    fn lmr_asks_about_quiet_moves() {
        let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
        let policy = RecordingPolicy::pruning(false, false, true);
        classical(fen, 5, &policy);
        let calls = policy.lmr_calls.borrow();
        assert!(!calls.is_empty());
        for &(facts, depth) in calls.iter() {
            assert!(!facts.is_capture && !facts.gives_check, "{facts:?}");
            assert!(depth >= Depth::new(3), "{depth:?}");
        }
    }

    /// The reduction of the formula, one less in the principal variation, moved by the
    /// adjustment, and bounded to [0, depth − 2].
    #[test]
    fn late_move_reductions() {
        let r = |depth, index, pv, adjustment| {
            late_move_reduction(Depth::new(depth), index, pv, adjustment).get()
        };
        // ⌊0.75 + ln 3 · ln 2 / 2.25⌋ = ⌊1.09⌋.
        assert_eq!(r(3, 2, false, 0), 1);
        assert_eq!(r(3, 2, true, 0), 0);
        assert_eq!(r(3, 1, false, 0), 0);
        // ⌊0.75 + ln 10 · ln 30 / 2.25⌋ = ⌊4.23⌋.
        assert_eq!(r(10, 30, false, 0), 4);
        assert_eq!(r(10, 30, true, 0), 3);
        assert_eq!(r(10, 30, false, -2), 2);
        assert_eq!(r(10, 30, false, 3), 7);
        assert_eq!(r(10, 30, false, 10), 8);
        assert_eq!(r(10, 30, false, i32::MIN), 0);
        assert_eq!(r(10, 30, false, i32::MAX), 8);
        // ⌊0.75 + ln 20 · ln 60 / 2.25⌋ = ⌊6.73⌋.
        assert_eq!(r(20, 60, false, 0), 6);
        assert_eq!(r(3, 200, false, 5), 1);
    }

    /// A node in check reduces none of its evasions: with three plies left, three quiet king
    /// moves and a window none of them reaches, the policy is never asked.
    #[test]
    fn no_reduction_in_check() {
        let mut pos = position("4k3/8/8/8/8/8/8/r3K2R w K - 0 1");
        assert!(pos.in_check());
        let policy = RecordingPolicy::pruning(false, false, true);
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
        let mut line = Vec::new();
        search.pvs(
            &mut pos,
            Depth::new(3),
            ply(1),
            Score::cp(999),
            Score::cp(1000),
            &mut line,
            false,
        );
        // No evasion reaches the window, so every one is searched.
        assert_eq!(*policy.lmr_calls.borrow(), Vec::new());
    }

    /// The formula of the reductions stays at least 10⁻⁶ away from every whole number for depths
    /// and indices up to 255, so a difference in the last bit of `ln` between machines cannot
    /// change a reduction, and the bench stays the same everywhere.
    #[test]
    fn reductions_round_the_same_everywhere() {
        for depth in 1..=255_u32 {
            for index in 1..=255_u32 {
                let value = 0.75 + f64::from(depth).ln() * f64::from(index).ln() / 2.25;
                let distance = (value - value.round()).abs();
                assert!(distance > 1e-6, "{depth}, {index}: {value}");
            }
        }
    }

    /// The null move searches one ply for the pass and 3 plies plus a quarter of the depth less.
    #[test]
    fn null_move_depth_grows_with_a_quarter_of_the_depth() {
        for (depth, reduced) in [(3, -1), (4, -1), (8, 2), (12, 5), (20, 11)] {
            assert_eq!(
                null_move_depth(Depth::new(depth)),
                Depth::new(reduced),
                "{depth}"
            );
        }
    }

    /// The rules of a null move that need no evaluation: three plies left, not in check, and a
    /// piece of the side to move other than pawns and its king.
    #[test]
    fn rules_of_a_null_move() {
        let depth = Depth::new(3);
        assert!(may_pass(&Position::startpos(), depth));
        assert!(!may_pass(&Position::startpos(), Depth::new(2)));
        // Black, with a knight, is in check from the bishop on b5, but not from one on c5.
        assert!(!may_pass(
            &position("4k3/8/8/1B6/8/8/8/n3K3 b - - 0 1"),
            depth
        ));
        assert!(may_pass(
            &position("4k3/8/8/2B5/8/8/8/n3K3 b - - 0 1"),
            depth
        ));
        // Black has only pawns, though White has a rook.
        assert!(!may_pass(
            &position("4k3/4p3/8/8/8/8/8/R3K3 b - - 0 1"),
            depth
        ));
        assert!(may_pass(
            &position("4k3/4p3/8/8/8/8/8/R3K3 w - - 0 1"),
            depth
        ));
        for piece in ["n", "b", "r", "q"] {
            let fen = format!("4k3/4p3/{piece}7/8/8/8/8/4K3 b - - 0 1");
            assert!(may_pass(&position(&fen), depth), "{fen}");
        }
    }

    /// An evaluation that finds the side to move a rook ahead in every position, so that both
    /// sides would pass in turn if the search let them.
    #[derive(Copy, Clone, Debug, Default)]
    struct AlwaysAhead;

    /// Five hundred centipawns for the side to move.
    impl Evaluator for AlwaysAhead {
        fn evaluate(&mut self, _pos: &Position) -> Score {
            Score::cp(500)
        }
    }

    /// A node reached by a null move tries none itself; another node with the same position and
    /// window does. With three plies left, no node below either has the depth to try one. The
    /// pass itself marks the node it searches.
    #[test]
    fn no_null_move_after_a_null_move() {
        for after_null in [false, true] {
            let mut pos = Position::startpos();
            let policy = RecordingPolicy::pruning(true, false, false);
            let mut eval = AlwaysAhead;
            let mut tables = Tables::new(0);
            let stop = AtomicBool::new(false);
            let mut search = Search::new(
                &mut eval,
                &policy,
                &mut tables,
                Color::White,
                Budget::new(None, None, &stop),
            );
            let beta = Score::cp(100);
            let mut line = Vec::new();
            search.pvs(
                &mut pos,
                Depth::new(3),
                ply(1),
                Score::cp(99),
                beta,
                &mut line,
                after_null,
            );
            let expected = if after_null {
                vec![]
            } else {
                vec![Depth::new(3)]
            };
            assert_eq!(*policy.null_calls.borrow(), expected, "{after_null}");
        }
        // The pass of a node with nine plies left searches three plies below it, where the same
        // node would try a null move if the pass did not mark it.
        let mut pos = Position::startpos();
        let policy = RecordingPolicy::pruning(true, false, false);
        let mut eval = AlwaysAhead;
        let mut tables = Tables::new(0);
        let stop = AtomicBool::new(false);
        let mut search = Search::new(
            &mut eval,
            &policy,
            &mut tables,
            Color::White,
            Budget::new(None, None, &stop),
        );
        let score = search.null_move(&mut pos, Depth::new(9), ply(1), Score::cp(100));
        assert!(score.is_some());
        assert!(policy.null_calls.borrow().is_empty());
    }

    /// A node whose beta is a mate score tries no null move, since cutting it with beta would
    /// claim a mate nearer the root than the node, which the table cannot store; a node whose beta
    /// is one centipawn less does.
    #[test]
    fn no_null_move_against_a_mate_bound() {
        for (beta, calls) in [
            (-Score::mate_in(ply(2)), 0),
            (Score::from_raw(-31_000).unwrap_or(Score::DRAW), 1),
        ] {
            let mut pos = Position::startpos();
            let policy = RecordingPolicy::pruning(true, false, false);
            let mut eval = AlwaysAhead;
            let mut tables = Tables::new(0);
            let stop = AtomicBool::new(false);
            let mut search = Search::new(
                &mut eval,
                &policy,
                &mut tables,
                Color::White,
                Budget::new(None, None, &stop),
            );
            let alpha = Score::from_raw(beta.get() - 1).unwrap_or(beta);
            let mut line = Vec::new();
            search.pvs(
                &mut pos,
                Depth::new(3),
                ply(10),
                alpha,
                beta,
                &mut line,
                false,
            );
            assert_eq!(policy.null_calls.borrow().len(), calls, "{beta:?}");
        }
    }

    /// A null move that fails high with a mate score cuts the node with beta instead.
    #[test]
    fn null_move_proves_no_mate() {
        let beta = Score::cp(50);
        assert_eq!(null_cutoff(Score::cp(80), beta), Score::cp(80));
        assert_eq!(null_cutoff(Score::mate_in(ply(7)), beta), beta);
    }

    /// In a pawn ending no null move is tried, so the search is the one without pruning: the
    /// mutual zugzwang keeps the score that depends on who is to move.
    #[test]
    fn pawn_zugzwang() {
        for fen in [
            "8/8/8/4k3/4P3/4K3/8/8 w - - 0 1",
            "8/8/8/4k3/4P3/4K3/8/8 b - - 0 1",
        ] {
            let policy = RecordingPolicy::pruning(true, false, false);
            let pruned = classical(fen, 9, &policy);
            assert!(policy.null_calls.borrow().is_empty(), "{fen}");
            let plain = classical(fen, 9, NoPruning);
            assert_eq!(
                (pruned.score, pruned.best, pruned.nodes),
                (plain.score, plain.best, plain.nodes),
                "{fen}"
            );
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
            // Pruning gives up the exact score by design; without it the search keeps it.
            let mut searcher = crate::Searcher::new(NoisyEval, NoPruning, 1);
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
