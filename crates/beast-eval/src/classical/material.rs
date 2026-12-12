//! The material term: the value of every piece, and the bishop pair (ADR 0033).

use beast_core::position::Position;
use beast_core::types::{Color, PieceKind, TaperedScore};

use super::{MaterialParams, PIECE_KINDS};

/// The material of `color`: the value of each of its pieces, and the bishop pair bonus when it
/// has two or more bishops.
pub(super) fn material(pos: &Position, params: &MaterialParams, color: Color) -> TaperedScore {
    let pieces: TaperedScore = PIECE_KINDS
        .into_iter()
        .map(|kind| params.value(kind) * pos.pieces(color, kind).len().cast_signed())
        .sum();
    let pair = if pos.pieces(color, PieceKind::Bishop).len() >= 2 {
        params.bishop_pair
    } else {
        TaperedScore::ZERO
    };
    pieces + pair
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EvalParams;
    use crate::classical::tests::position;

    /// The material of `color` in `fen` under the default weights.
    fn of(fen: &str, color: Color) -> TaperedScore {
        material(&position(fen), &EvalParams::default().material, color)
    }

    /// Each piece adds its value, the king adds nothing, and the starting sides are equal.
    #[test]
    fn pieces_add_their_values() {
        let params = EvalParams::default().material;
        assert_eq!(
            of("4k3/8/8/8/8/8/8/4K3 w - - 0 1", Color::White),
            TaperedScore::ZERO
        );
        assert_eq!(
            of("4k3/8/8/8/8/8/PP6/3QK1N1 w - - 0 1", Color::White),
            params.queen + params.knight + params.pawn * 2
        );
        assert_eq!(
            of("4k3/8/8/8/8/8/PP6/3QK1N1 w - - 0 1", Color::Black),
            TaperedScore::ZERO
        );
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        assert_eq!(of(start, Color::White), of(start, Color::Black));
        assert_eq!(
            of(start, Color::White),
            params.pawn * 8
                + params.knight * 2
                + params.bishop * 2
                + params.rook * 2
                + params.queen
                + params.bishop_pair
        );
    }

    /// Two bishops earn the pair bonus, one does not, and neither do two knights.
    #[test]
    fn bishop_pair() {
        let params = EvalParams::default().material;
        assert_eq!(
            of("4k3/8/8/8/8/8/8/2B1KB2 w - - 0 1", Color::White),
            params.bishop * 2 + params.bishop_pair
        );
        assert_eq!(
            of("4k3/8/8/8/8/8/8/2B1K3 w - - 0 1", Color::White),
            params.bishop
        );
        assert_eq!(
            of("4k3/8/8/8/8/8/8/1N2K1N1 w - - 0 1", Color::White),
            params.knight * 2
        );
        assert_eq!(
            of("2b1kb2/8/8/8/8/8/8/4K3 w - - 0 1", Color::Black),
            params.bishop * 2 + params.bishop_pair
        );
    }
}
