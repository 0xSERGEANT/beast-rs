//! The initiative terms: development, open lines toward the enemy king, pawn storm and the number
//! of pieces attacking the enemy king zone (ADR 0055).

use beast_core::position::Position;
use beast_core::types::{Color, File, PieceKind, Rank, SquareSet, TaperedScore};

use super::InitiativeParams;

/// The knights and bishops of `color` that are not on a start square of their kind, b1 and g1
/// for knights and c1 and f1 for bishops, on rank 8 for Black.
pub(super) fn development(pos: &Position, params: &InitiativeParams, color: Color) -> TaperedScore {
    let back = SquareSet::rank(relative_rank(color, 0));
    let starts = [
        (PieceKind::Knight, [File::B, File::G]),
        (PieceKind::Bishop, [File::C, File::F]),
    ];
    let developed: u32 = starts
        .into_iter()
        .map(|(kind, [first, second])| {
            let home = back & (SquareSet::file(first) | SquareSet::file(second));
            (pos.pieces(color, kind) & !home).len()
        })
        .sum();
    params.development * developed.cast_signed()
}

/// The files at and next to the enemy king of `color` on which `color` has no pawn.
pub(super) fn open_lines(pos: &Position, params: &InitiativeParams, color: Color) -> TaperedScore {
    let pawns = pos.pieces(color, PieceKind::Pawn);
    let open = king_files(pos, color)
        .filter(|&file| SquareSet::file(file) & pawns == SquareSet::EMPTY)
        .count();
    // Invariant: the king has at most three files at and next to it.
    params.open_lines * i32::try_from(open).expect("at most three files")
}

/// The pawns of `color` on the files at and next to the enemy king, on ranks 4, 5 or 6 counted
/// from the side of `color`.
pub(super) fn pawn_storm(pos: &Position, params: &InitiativeParams, color: Color) -> TaperedScore {
    let files =
        king_files(pos, color).fold(SquareSet::EMPTY, |set, file| set | SquareSet::file(file));
    let ranks = [3, 4, 5].into_iter().fold(SquareSet::EMPTY, |set, index| {
        set | SquareSet::rank(relative_rank(color, index))
    });
    let storm = pos.pieces(color, PieceKind::Pawn) & files & ranks;
    params.pawn_storm * storm.len().cast_signed()
}

/// The weight for the number of knights, bishops, rooks and queens of `color` that attack at
/// least one square of the enemy king zone (ADR 0030).
pub(super) fn attackers(pos: &Position, params: &InitiativeParams, color: Color) -> TaperedScore {
    let zone = pos.king_zone(!color);
    let kinds = [
        PieceKind::Knight,
        PieceKind::Bishop,
        PieceKind::Rook,
        PieceKind::Queen,
    ];
    let count = kinds
        .into_iter()
        .flat_map(|kind| pos.pieces(color, kind).iter())
        .filter(|&sq| pos.attacks_from(sq) & zone != SquareSet::EMPTY)
        .count();
    params.per_attackers(count)
}

/// The file of the enemy king of `color` and the files next to it, two on an edge.
fn king_files(pos: &Position, color: Color) -> impl Iterator<Item = File> {
    let king = pos.king_square(!color).file().index();
    (king.saturating_sub(1)..=king + 1).filter_map(File::from_index)
}

/// The rank `index` ranks away from the back rank of `color`, `index` in `0..8`.
fn relative_rank(color: Color, index: u8) -> Rank {
    let index = match color {
        Color::White => index,
        Color::Black => 7 - index,
    };
    // Invariant: the callers pass an index in `0..8`, so both forms are in `0..8`.
    Rank::from_index(index).expect("a rank index in 0..8")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EvalParams;
    use crate::classical::tests::{initiative, position};

    /// The four initiative terms of `color` in `fen` under the test weights of
    /// [`initiative`].
    fn of(fen: &str, color: Color) -> [TaperedScore; 4] {
        let pos = position(fen);
        let params = initiative().initiative;
        [
            development(&pos, &params, color),
            open_lines(&pos, &params, color),
            pawn_storm(&pos, &params, color),
            attackers(&pos, &params, color),
        ]
    }

    /// The test weight of each term.
    fn weights() -> InitiativeParams {
        initiative().initiative
    }

    /// Knights and bishops off a start square of their kind count; one on a start square of the
    /// other kind or of the other color counts too, and pieces that are gone do not.
    #[test]
    fn developed_pieces() {
        let weight = weights().development;
        let cases = [
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                0,
                0,
            ),
            (
                "r1bqkbnr/pppppppp/2n5/8/2B5/5N2/PPPPPPPP/RNBQK2R b KQkq - 3 2",
                2,
                1,
            ),
            ("1N2k1n1/8/8/8/8/8/8/1B2K1N1 w - - 0 1", 2, 0),
            ("4k3/8/8/8/8/8/8/4K3 w - - 0 1", 0, 0),
            ("2b1kb2/8/8/3B4/8/8/8/4K3 w - - 0 1", 1, 0),
        ];
        for (fen, white, black) in cases {
            assert_eq!(of(fen, Color::White)[0], weight * white, "{fen}");
            assert_eq!(of(fen, Color::Black)[0], weight * black, "{fen}");
        }
    }

    /// Only own pawns close a file, and a king on an edge has two files.
    #[test]
    fn open_files_at_the_enemy_king() {
        let weight = weights().open_lines;
        let cases = [
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                0,
                0,
            ),
            ("4k3/8/8/8/8/8/PPP2PPP/4K3 w - - 0 1", 2, 3),
            ("k7/8/8/8/8/8/1PPPPPPP/4K3 w - - 0 1", 1, 3),
            ("4k3/3ppp2/8/8/8/8/8/4K3 w - - 0 1", 3, 0),
            ("7k/6pp/8/8/8/8/6P1/K7 w - - 0 1", 1, 2),
        ];
        for (fen, white, black) in cases {
            assert_eq!(of(fen, Color::White)[1], weight * white, "{fen}");
            assert_eq!(of(fen, Color::Black)[1], weight * black, "{fen}");
        }
    }

    /// Pawns on ranks 4 to 6 from their own side on the files at and next to the enemy king
    /// storm; pawns on other ranks or files do not.
    #[test]
    fn pawns_storming_the_king() {
        let weight = weights().pawn_storm;
        let cases = [
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                0,
                0,
            ),
            ("6k1/P7/6P1/7P/5P2/5P2/8/4K3 w - - 0 1", 3, 0),
            ("4k3/8/7p/5p2/6p1/7p/8/6K1 b - - 0 1", 0, 3),
            ("k7/8/1P6/P7/2P5/8/8/4K3 w - - 0 1", 2, 0),
            ("2k5/2P5/8/3P4/8/8/8/4K3 w - - 0 1", 1, 0),
            ("4k3/8/8/8/8/8/3pp3/4K3 w - - 0 1", 0, 0),
        ];
        for (fen, white, black) in cases {
            assert_eq!(of(fen, Color::White)[2], weight * white, "{fen}");
            assert_eq!(of(fen, Color::Black)[2], weight * black, "{fen}");
        }
    }

    /// Each knight, bishop, rook or queen attacking a square of the enemy king zone counts once,
    /// whatever it attacks; four or more share one weight, and pawns and kings do not count.
    #[test]
    fn pieces_attacking_the_king_zone() {
        let weights = weights();
        let cases = [
            ("4k3/8/8/8/8/8/8/K3R3 b - - 0 1", 1, 0),
            ("4k3/8/8/7Q/B7/8/8/K7 b - - 0 1", 2, 0),
            ("4k3/8/7Q/6N1/8/B7/8/K2R4 w - - 0 1", 4, 0),
            ("4k3/8/7Q/6N1/8/B7/8/K2R1R2 w - - 0 1", 5, 0),
            ("8/8/8/8/8/3k4/3P4/3K4 w - - 0 1", 0, 0),
            ("4k3/8/8/8/8/8/3n4/r3K3 w - - 0 1", 0, 2),
            ("4k3/8/8/8/8/8/8/N3K3 w - - 0 1", 0, 0),
        ];
        for (fen, white, black) in cases {
            assert_eq!(
                of(fen, Color::White)[3],
                weights.per_attackers(white),
                "{fen}"
            );
            assert_eq!(
                of(fen, Color::Black)[3],
                weights.per_attackers(black),
                "{fen}"
            );
        }
    }

    /// Under the default weights every initiative term is zero.
    #[test]
    fn default_weights_turn_the_terms_off() {
        let params = EvalParams::default().initiative;
        let pos = position("4k3/8/7Q/6N1/8/B7/PPP2PPP/K2R1R2 w - - 0 1");
        for color in [Color::White, Color::Black] {
            for term in [development, open_lines, pawn_storm, attackers] {
                assert_eq!(term(&pos, &params, color), TaperedScore::ZERO);
            }
        }
    }
}
