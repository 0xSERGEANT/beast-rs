//! The mobility term: the safe squares that each knight, bishop, rook and queen attacks
//! (ADR 0033).

use beast_core::position::Position;
use beast_core::types::{Color, PieceKind, SquareSet, TaperedScore};

use super::{MobilityParams, PIECE_KINDS};

/// The mobility of `color`: for each of its knights, bishops, rooks and queens, the squares it
/// attacks that hold no piece of `color` and that no enemy pawn attacks, times the weight of its
/// kind. Pins are not taken into account.
pub(super) fn mobility(pos: &Position, params: &MobilityParams, color: Color) -> TaperedScore {
    let safe = !(pos.occupied_by(color) | pawn_attacks(pos, !color));
    PIECE_KINDS
        .into_iter()
        .flat_map(|kind| {
            let weight = params.per_square(kind);
            pos.pieces(color, kind)
                .iter()
                .map(move |sq| weight * (pos.attacks_from(sq) & safe).len().cast_signed())
        })
        .sum()
}

/// Every square that a pawn of `color` attacks.
pub(super) fn pawn_attacks(pos: &Position, color: Color) -> SquareSet {
    pos.pieces(color, PieceKind::Pawn)
        .iter()
        .fold(SquareSet::EMPTY, |set, sq| set | pos.attacks_from(sq))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EvalParams;
    use crate::classical::tests::{position, set};

    /// The mobility of `color` in `fen` under the default weights.
    fn of(fen: &str, color: Color) -> TaperedScore {
        mobility(&position(fen), &EvalParams::default().mobility, color)
    }

    /// A free knight has eight squares; squares of its own pieces do not count.
    #[test]
    fn own_pieces_take_squares() {
        let knight = EvalParams::default().mobility.knight;
        assert_eq!(
            of("4k3/8/8/8/3N4/8/8/4K3 w - - 0 1", Color::White),
            knight * 8
        );
        assert_eq!(
            of("4k3/8/8/8/3N4/8/2P1P3/4K3 w - - 0 1", Color::White),
            knight * 6
        );
    }

    /// A square that an enemy pawn attacks does not count, an enemy piece to capture does.
    #[test]
    fn enemy_pawns_take_squares() {
        let knight = EvalParams::default().mobility.knight;
        assert_eq!(
            of("4k3/8/6p1/1n6/3N4/8/8/4K3 w - - 0 1", Color::White),
            knight * 7
        );
        let pos = position("4k3/8/6p1/8/8/8/8/4K3 w - - 0 1");
        assert_eq!(pawn_attacks(&pos, Color::Black), set(&["f5", "h5"]));
    }

    /// Sliders stop at the first piece; every kind has its own weight.
    #[test]
    fn sliders_and_weights() {
        let params = EvalParams::default().mobility;
        // The rook on a1 reaches a2 to a8 and b1 to d1, stopping at its own king on e1.
        assert_eq!(
            of("4k3/8/8/8/8/8/8/R3K3 w - - 0 1", Color::White),
            params.rook * 10
        );
        // The bishop on c1 stops at its own pawn on d2 and reaches b2 and a3.
        assert_eq!(
            of("4k3/8/8/8/8/8/3P4/2B1K3 w - - 0 1", Color::White),
            params.bishop * 2
        );
        // The queen on d1 reaches d2 to d8, a1 to c1, and the two diagonals from it.
        assert_eq!(
            of("4k3/8/8/8/8/8/8/3QK3 w - - 0 1", Color::White),
            params.queen * 17
        );
    }

    /// Pawns and kings have no mobility, and Black counts like White in the mirrored position.
    #[test]
    fn pawns_and_kings_have_none() {
        assert_eq!(
            of("4k3/pppppppp/8/8/8/8/PPPPPPPP/4K3 w - - 0 1", Color::White),
            TaperedScore::ZERO
        );
        let pos = position("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
        let params = EvalParams::default().mobility;
        for color in [Color::White, Color::Black] {
            assert_eq!(
                mobility(&pos, &params, color),
                mobility(&pos.mirrored(), &params, !color)
            );
        }
    }
}
