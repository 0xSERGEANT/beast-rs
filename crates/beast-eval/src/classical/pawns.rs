//! The pawn structure terms: isolated, doubled and passed pawns (ADR 0033).

use beast_core::position::Position;
use beast_core::types::{Color, PieceKind, Square, SquareSet, TaperedScore};

use super::{PawnParams, square_set};

/// The penalty of `color` for its isolated pawns: those with no pawn of `color` on an adjacent
/// file.
pub(super) fn isolated(pos: &Position, params: &PawnParams, color: Color) -> TaperedScore {
    let own = pos.pieces(color, PieceKind::Pawn);
    params.isolated
        * count(own, |sq| {
            square_set(sq).adjacent_files() & own == SquareSet::EMPTY
        })
}

/// The penalty of `color` for its doubled pawns: those with a pawn of `color` ahead on the same
/// file, so a file of `n` pawns counts `n - 1`.
pub(super) fn doubled(pos: &Position, params: &PawnParams, color: Color) -> TaperedScore {
    let own = pos.pieces(color, PieceKind::Pawn);
    params.doubled
        * count(own, |sq| {
            square_set(sq).fill_forward(color) & own != SquareSet::EMPTY
        })
}

/// The bonus of `color` for its passed pawns: those with no enemy pawn ahead on their own or an
/// adjacent file, each by its rank counted from its own side.
pub(super) fn passed(pos: &Position, params: &PawnParams, color: Color) -> TaperedScore {
    let enemy = pos.pieces(!color, PieceKind::Pawn);
    pos.pieces(color, PieceKind::Pawn)
        .iter()
        .filter(|&sq| front_span(sq, color) & enemy == SquareSet::EMPTY)
        .map(|sq| params.passed_on(relative_rank(sq, color)))
        .sum()
}

/// The squares ahead of a pawn of `color` on `sq`, on its own file and the adjacent files.
fn front_span(sq: Square, color: Color) -> SquareSet {
    let pawn = square_set(sq);
    let beside = pawn.adjacent_files() & SquareSet::rank(sq.rank());
    (pawn | beside).fill_forward(color)
}

/// The rank of `sq` counted from the back rank of `color`, `0..8`.
fn relative_rank(sq: Square, color: Color) -> usize {
    let rank = usize::from(sq.rank().index());
    match color {
        Color::White => rank,
        Color::Black => 7 - rank,
    }
}

/// The number of squares of `set` that satisfy `test`, as a factor of a weight.
fn count(set: SquareSet, test: impl Fn(Square) -> bool) -> i32 {
    // Invariant: a set has at most 64 squares.
    i32::try_from(set.iter().filter(|&sq| test(sq)).count()).expect("at most 64 squares")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EvalParams;
    use crate::classical::tests::{position, set, sq};

    /// The three pawn terms of `color` in `fen` under the default weights.
    fn of(fen: &str, color: Color) -> [TaperedScore; 3] {
        let pos = position(fen);
        let params = EvalParams::default().pawns;
        [
            isolated(&pos, &params, color),
            doubled(&pos, &params, color),
            passed(&pos, &params, color),
        ]
    }

    /// A pawn without a neighbour file pawn is isolated; neighbours on any rank count.
    #[test]
    fn isolated_pawns() {
        let isolated = EvalParams::default().pawns.isolated;
        assert_eq!(
            of("4k3/8/8/8/8/8/P1P5/4K3 w - - 0 1", Color::White)[0],
            isolated * 2
        );
        assert_eq!(
            of("4k3/8/8/8/8/8/PP1P4/4K3 w - - 0 1", Color::White)[0],
            isolated
        );
        assert_eq!(
            of("4k3/8/8/8/1P6/8/P1P5/4K3 w - - 0 1", Color::White)[0],
            TaperedScore::ZERO
        );
        assert_eq!(
            of("4k3/p7/8/8/8/8/1P6/4K3 w - - 0 1", Color::White)[0],
            isolated
        );
    }

    /// Each pawn with a pawn of its side ahead on its file is doubled, behind is not.
    #[test]
    fn doubled_pawns() {
        let doubled = EvalParams::default().pawns.doubled;
        assert_eq!(
            of("4k3/8/8/8/8/4P3/4P3/4K3 w - - 0 1", Color::White)[1],
            doubled
        );
        assert_eq!(
            of("4k3/8/8/8/4P3/4P3/4P3/K7 w - - 0 1", Color::White)[1],
            doubled * 2
        );
        assert_eq!(
            of("4k3/4p3/4p3/8/8/8/8/4K3 w - - 0 1", Color::Black)[1],
            doubled
        );
        assert_eq!(
            of("4k3/4p3/8/8/8/8/4P3/4K3 w - - 0 1", Color::White)[1],
            TaperedScore::ZERO
        );
    }

    /// An enemy pawn ahead on the own or an adjacent file stops a passed pawn; one behind, or
    /// two files away, does not. The bonus grows with the rank from the pawn's own side.
    #[test]
    fn passed_pawns() {
        let pawns = EvalParams::default().pawns;
        let fifth = pawns.passed_on(4);
        assert_eq!(
            of("4k3/8/5p2/4P3/8/8/8/4K3 w - - 0 1", Color::White)[2],
            TaperedScore::ZERO
        );
        assert_eq!(
            of("4k3/4p3/8/4P3/8/8/8/4K3 w - - 0 1", Color::White)[2],
            TaperedScore::ZERO
        );
        assert_eq!(
            of("4k3/8/2p5/4P3/8/8/8/4K3 w - - 0 1", Color::White)[2],
            fifth
        );
        assert_eq!(
            of("4k3/8/8/4P3/3p4/8/8/4K3 w - - 0 1", Color::White)[2],
            fifth
        );
        assert_eq!(
            of("4k3/8/8/8/4p3/8/8/4K3 w - - 0 1", Color::Black)[2],
            fifth
        );
        assert_eq!(
            of("4k3/P7/8/8/8/8/7P/4K3 w - - 0 1", Color::White)[2],
            pawns.passed_on(6) + pawns.passed_on(1)
        );
        assert_eq!(pawns.passed_on(0), TaperedScore::ZERO);
        assert_eq!(pawns.passed_on(7), TaperedScore::ZERO);
        assert_eq!(pawns.passed_on(1), pawns.passed[0]);
    }

    /// The front span covers the own and the adjacent files ahead of the pawn, toward the
    /// opponent of its color.
    #[test]
    fn front_spans() {
        assert_eq!(
            front_span(sq("a6"), Color::White),
            set(&["a7", "a8", "b7", "b8"])
        );
        assert_eq!(
            front_span(sq("e3"), Color::Black),
            set(&["d2", "d1", "e2", "e1", "f2", "f1"])
        );
        assert_eq!(relative_rank(sq("e3"), Color::Black), 5);
        assert_eq!(relative_rank(sq("e3"), Color::White), 2);
    }
}
