//! The piece-square term: the value of each piece on its square, from the table of its kind
//! (ADR 0033).

use beast_core::position::Position;
use beast_core::types::{Color, Square, TaperedScore};

use super::{PIECE_KINDS, PsqtParams};

/// The placement of `color`: the table value of each of its pieces on its square.
pub(super) fn placement(pos: &Position, params: &PsqtParams, color: Color) -> TaperedScore {
    PIECE_KINDS
        .into_iter()
        .flat_map(|kind| {
            let table = params.table(kind);
            pos.pieces(color, kind)
                .iter()
                .map(move |sq| table.get(from_white(sq, color)))
        })
        .sum()
}

/// The square that `sq` is for a piece of `color` as White sees the board: `sq` itself for
/// White, the square mirrored across the middle of the board for Black.
fn from_white(sq: Square, color: Color) -> Square {
    match color {
        Color::White => sq,
        Color::Black => sq.flip_vertical(),
    }
}

#[cfg(test)]
mod tests {
    use beast_core::types::PieceKind;

    use super::*;
    use crate::EvalParams;
    use crate::classical::tests::{position, sq};

    /// The placement of `color` in `fen` under the default weights.
    fn of(fen: &str, color: Color) -> TaperedScore {
        placement(&position(fen), &EvalParams::default().psqt, color)
    }

    /// Each piece adds the value of its square, kings included.
    #[test]
    fn pieces_add_their_squares() {
        let psqt = EvalParams::default().psqt;
        assert_eq!(
            of("4k3/8/8/8/3N4/8/4P3/4K3 w - - 0 1", Color::White),
            psqt.knight.get(sq("d4")) + psqt.pawn.get(sq("e2")) + psqt.king.get(sq("e1"))
        );
        assert_eq!(
            of("4k3/8/8/8/3N4/8/4P3/4K3 w - - 0 1", Color::Black),
            psqt.king.get(sq("e1"))
        );
    }

    /// A piece of Black reads its table mirrored: a black knight on b8 counts as a white one on
    /// b1, and a black pawn on d2 as a white one on d7.
    #[test]
    fn black_reads_the_table_mirrored() {
        let psqt = EvalParams::default().psqt;
        assert_eq!(from_white(sq("b8"), Color::Black), sq("b1"));
        assert_eq!(from_white(sq("b8"), Color::White), sq("b8"));
        assert_eq!(
            of("1n2k3/8/8/8/8/8/3p4/K7 b - - 0 1", Color::Black),
            psqt.knight.get(sq("b1")) + psqt.pawn.get(sq("d7")) + psqt.king.get(sq("e1"))
        );
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        assert_eq!(of(start, Color::White), of(start, Color::Black));
        assert_ne!(
            psqt.table(PieceKind::Knight).get(sq("b1")),
            psqt.table(PieceKind::Knight).get(sq("b8"))
        );
    }
}
