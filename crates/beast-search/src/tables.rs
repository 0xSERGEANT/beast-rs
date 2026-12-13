//! The tables a [`Searcher`](crate::Searcher) keeps between searches: the transposition table
//! (ADR 0036), and the killer moves and the history of quiet moves (ADR 0037), which order the
//! quiet moves.

use beast_core::types::{Color, Depth, Move, Ply};

use crate::tt::TranspositionTable;

/// The bound of every history value: updates keep it within `±HISTORY_MAX`.
pub(crate) const HISTORY_MAX: i32 = 16_384;

/// The number of plies the search can reach, `Ply::MAX` included.
const PLIES: usize = Ply::MAX.get() as usize + 1;

/// Every table of a searcher.
#[derive(Clone, Debug)]
pub(crate) struct Tables {
    /// The transposition table.
    pub(crate) tt: TranspositionTable,
    /// The killer moves by ply.
    pub(crate) killers: Killers,
    /// The history of quiet moves.
    pub(crate) history: History,
}

impl Tables {
    /// Empty tables, with a transposition table of `megabytes`.
    pub(crate) fn new(megabytes: usize) -> Self {
        Self {
            tt: TranspositionTable::new(megabytes),
            killers: Killers::new(),
            history: History::new(),
        }
    }

    /// Prepares the tables for a new search: the entries of the transposition table become
    /// replaceable and the killer moves are forgotten, while the history is kept.
    pub(crate) fn new_search(&mut self) {
        self.tt.new_search();
        self.killers.clear();
    }

    /// Empties every table, as if the searcher were new.
    pub(crate) fn clear(&mut self) {
        self.tt.clear();
        self.killers.clear();
        self.history.clear();
    }
}

/// Two quiet moves per ply that recently caused a cutoff there, the latest first.
#[derive(Clone, Debug)]
pub(crate) struct Killers(Box<[[Option<Move>; 2]; PLIES]>);

impl Killers {
    /// No killer moves at any ply.
    pub(crate) fn new() -> Self {
        Self(Box::new([[None; 2]; PLIES]))
    }

    /// The killer moves of `ply`, the latest first.
    pub(crate) fn get(&self, ply: Ply) -> [Option<Move>; 2] {
        self.0[usize::from(ply.get())]
    }

    /// Records the quiet move `mv` that caused a cutoff at `ply`: it becomes the first killer,
    /// and the old first the second, unless it already is the first.
    pub(crate) fn record(&mut self, ply: Ply, mv: Move) {
        let slot = &mut self.0[usize::from(ply.get())];
        if slot[0] != Some(mv) {
            slot[1] = slot[0];
            slot[0] = Some(mv);
        }
    }

    /// Forgets every killer move.
    pub(crate) fn clear(&mut self) {
        self.0.fill([None; 2]);
    }
}

/// A value for every quiet move by its color, origin and destination: high for moves that caused
/// cutoffs, low for moves searched before a cutoff that did not.
#[derive(Clone, Debug)]
pub(crate) struct History(Box<[[[i32; 64]; 64]]>);

impl History {
    /// Zero for every move.
    pub(crate) fn new() -> Self {
        Self(vec![[[0; 64]; 64]; 2].into_boxed_slice())
    }

    /// The value of `mv` played by `color`.
    pub(crate) fn get(&self, color: Color, mv: Move) -> i32 {
        self.0[color as usize][usize::from(mv.from().index())][usize::from(mv.to().index())]
    }

    /// Rewards `mv` of `color` for a cutoff at `depth` with `depth²`.
    pub(crate) fn reward(&mut self, color: Color, mv: Move, depth: Depth) {
        self.update(color, mv, bonus(depth));
    }

    /// Penalizes `mv` of `color`, searched before a cutoff at `depth`, by `depth²`.
    pub(crate) fn penalize(&mut self, color: Color, mv: Move, depth: Depth) {
        self.update(color, mv, -bonus(depth));
    }

    /// Moves the value of `mv` by `change`, less the nearer it already is to the bound:
    /// `h += change - h * |change| / HISTORY_MAX`, which keeps it within `±HISTORY_MAX`.
    fn update(&mut self, color: Color, mv: Move, change: i32) {
        let value = &mut self.0[color as usize][usize::from(mv.from().index())]
            [usize::from(mv.to().index())];
        *value += change - *value * change.abs() / HISTORY_MAX;
    }

    /// Sets every value to zero.
    pub(crate) fn clear(&mut self) {
        self.0.fill([[0; 64]; 64]);
    }
}

/// The change of a history value for a cutoff at `depth`: `depth²`, at most `HISTORY_MAX`.
fn bonus(depth: Depth) -> i32 {
    let depth = depth.get().clamp(0, 128);
    (depth * depth).min(HISTORY_MAX)
}

#[cfg(test)]
mod tests {
    use beast_core::types::Square;

    use super::*;

    /// A quiet move from the square with index `from` to `to`.
    fn mv(from: u8, to: u8) -> Move {
        let square = |index| Square::from_index(index).unwrap_or_else(|| panic!("{index}"));
        Move::new(square(from), square(to))
    }

    /// A new search forgets the killer moves and keeps the history; `clear` forgets both.
    #[test]
    fn new_search_and_clear() {
        let mut tables = Tables::new(0);
        let ply = Ply::new(2).unwrap_or(Ply::MAX);
        tables.killers.record(ply, mv(1, 18));
        tables
            .history
            .reward(Color::White, mv(1, 18), Depth::new(4));
        tables.new_search();
        assert_eq!(tables.killers.get(ply), [None, None]);
        assert_eq!(tables.history.get(Color::White, mv(1, 18)), 16);
        tables.killers.record(ply, mv(1, 18));
        tables.clear();
        assert_eq!(tables.killers.get(ply), [None, None]);
        assert_eq!(tables.history.get(Color::White, mv(1, 18)), 0);
    }

    /// A new killer moves the old first one to second; recording the first again changes nothing;
    /// plies are separate.
    #[test]
    fn killers_shift() {
        let mut killers = Killers::new();
        let ply = Ply::new(3).unwrap_or(Ply::MAX);
        assert_eq!(killers.get(ply), [None, None]);
        killers.record(ply, mv(1, 18));
        killers.record(ply, mv(6, 21));
        assert_eq!(killers.get(ply), [Some(mv(6, 21)), Some(mv(1, 18))]);
        killers.record(ply, mv(6, 21));
        assert_eq!(killers.get(ply), [Some(mv(6, 21)), Some(mv(1, 18))]);
        killers.record(Ply::MAX, mv(12, 28));
        assert_eq!(killers.get(ply)[0], Some(mv(6, 21)));
        assert_eq!(killers.get(Ply::MAX)[0], Some(mv(12, 28)));
        killers.clear();
        assert_eq!(killers.get(ply), [None, None]);
    }

    /// A reward adds `depth²` to the move of its color only, a penalty subtracts it, and many
    /// updates stay within the bound.
    #[test]
    fn history_updates() {
        let mut history = History::new();
        let quiet = mv(6, 21);
        history.reward(Color::White, quiet, Depth::new(3));
        assert_eq!(history.get(Color::White, quiet), 9);
        assert_eq!(history.get(Color::Black, quiet), 0);
        assert_eq!(history.get(Color::White, mv(21, 6)), 0);
        history.penalize(Color::White, quiet, Depth::new(2));
        assert_eq!(
            history.get(Color::White, quiet),
            9 - 4 - 9 * 4 / HISTORY_MAX
        );
        for _ in 0..10_000 {
            history.reward(Color::Black, quiet, Depth::new(100));
        }
        let high = history.get(Color::Black, quiet);
        assert!((HISTORY_MAX - 199..=HISTORY_MAX).contains(&high), "{high}");
        for _ in 0..10_000 {
            history.penalize(Color::Black, quiet, Depth::new(100));
        }
        let low = history.get(Color::Black, quiet);
        assert!((-HISTORY_MAX..-HISTORY_MAX + 200).contains(&low), "{low}");
        history.clear();
        assert_eq!(history.get(Color::Black, quiet), 0);
        assert_eq!(bonus(Depth::new(-1)), 0);
        assert_eq!(bonus(Depth::new(200)), HISTORY_MAX);
    }
}
