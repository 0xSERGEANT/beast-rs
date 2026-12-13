//! The king safety terms: the attack on the enemy king zone and the pawn shield (ADR 0033).

use beast_core::position::Position;
use beast_core::types::{Color, PieceKind, SquareSet, TaperedScore};

use super::{AttackWeights, KingSafetyParams, PIECE_KINDS, square_set};

/// The attack of `color` on the enemy king: for each of its knights, bishops, rooks and queens,
/// the squares of the enemy king zone (ADR 0030) that it attacks, times the weight of its kind
/// in `weights`, the attack weights or the own attack weights (ADR 0057). The bonus goes to the
/// attacking side.
pub(super) fn king_attack(pos: &Position, weights: &AttackWeights, color: Color) -> TaperedScore {
    let zone = pos.king_zone(!color);
    PIECE_KINDS
        .into_iter()
        .flat_map(|kind| {
            let weight = weights.per_attack(kind);
            pos.pieces(color, kind)
                .iter()
                .map(move |sq| weight * (pos.attacks_from(sq) & zone).len().cast_signed())
        })
        .sum()
}

/// The pawn shield of the king of `color`: its pawns on the king's file and the adjacent files,
/// one rank ahead of the king and two ranks ahead.
pub(super) fn pawn_shield(pos: &Position, params: &KingSafetyParams, color: Color) -> TaperedScore {
    let king = pos.king_square(color);
    let files = SquareSet::file(king.file()) | square_set(king).adjacent_files();
    let pawns = pos.pieces(color, PieceKind::Pawn) & files;
    let first = SquareSet::rank(king.rank()).forward(color);
    let second = first.forward(color);
    params.shield_first * (pawns & first).len().cast_signed()
        + params.shield_second * (pawns & second).len().cast_signed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EvalParams;
    use crate::classical::tests::position;

    /// The king attack and the pawn shield of `color` in `fen` under the default weights.
    fn of(fen: &str, color: Color) -> [TaperedScore; 2] {
        let pos = position(fen);
        let params = EvalParams::default().king_safety;
        [
            king_attack(&pos, &params.attack(), color),
            pawn_shield(&pos, &params, color),
        ]
    }

    /// Each attacked square of the enemy king zone counts for the attacker, with the weight of
    /// its piece; the king square itself is part of the zone.
    #[test]
    fn attacks_on_the_king_zone() {
        let params = EvalParams::default().king_safety;
        // The rook on e1 attacks e7 and e8 of the zone d7–f8.
        assert_eq!(
            of("4k3/8/8/8/8/8/8/K3R3 b - - 0 1", Color::White)[0],
            params.rook * 2
        );
        assert_eq!(
            of("4k3/8/8/8/8/8/8/K3R3 b - - 0 1", Color::Black)[0],
            TaperedScore::ZERO
        );
        // The knight on g5 attacks f7 only.
        assert_eq!(
            of("4k3/8/8/6N1/8/8/8/K7 w - - 0 1", Color::White)[0],
            params.knight
        );
        // The bishop on a4 attacks d7 and e8, the queen on h5 f7 and e8.
        assert_eq!(
            of("4k3/8/8/7Q/B7/8/8/K7 b - - 0 1", Color::White)[0],
            params.bishop * 2 + params.queen * 2
        );
        // Pawns and kings do not count.
        assert_eq!(
            of("8/8/8/8/8/3k4/3P4/3K4 w - - 0 1", Color::White)[0],
            TaperedScore::ZERO
        );
    }

    /// Pawns one rank ahead on the king's file and its neighbours count as the first row, two
    /// ranks ahead as the second, anything else not at all.
    #[test]
    fn pawn_shields() {
        let params = EvalParams::default().king_safety;
        assert_eq!(
            of("4k3/8/8/8/8/8/5PPP/6K1 w - - 0 1", Color::White)[1],
            params.shield_first * 3
        );
        assert_eq!(
            of("4k3/8/8/8/7P/6P1/5P2/6K1 w - - 0 1", Color::White)[1],
            params.shield_first + params.shield_second
        );
        assert_eq!(
            of("4k3/8/8/8/8/8/P3P3/6K1 w - - 0 1", Color::White)[1],
            TaperedScore::ZERO
        );
        assert_eq!(
            of("6k1/5pp1/7p/8/8/8/8/4K3 w - - 0 1", Color::Black)[1],
            params.shield_first * 2 + params.shield_second
        );
        // A pawn behind the king is no shield.
        assert_eq!(
            of("4k3/8/8/8/8/6K1/6P1/8 w - - 0 1", Color::White)[1],
            TaperedScore::ZERO
        );
    }
}
