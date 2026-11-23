//! Slow but obviously correct attack sets: every jump is tried and every ray is walked square by
//! square with [`Square::offset`] until it leaves the board or reaches an occupied square.
//!
//! The module shares no code with the generator in `generator.rs`, so it is an independent check of
//! the magic and leaper tables. It exists only in tests and behind the `reference` feature.

use crate::bitboard::Bitboard;
use crate::types::{Color, Square};

/// The four diagonal directions as `(files, ranks)` steps.
const BISHOP_DIRECTIONS: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

/// The four file and rank directions as `(files, ranks)` steps.
const ROOK_DIRECTIONS: [(i8, i8); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];

/// The eight knight jumps as `(files, ranks)` offsets.
const KNIGHT_JUMPS: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];

/// The eight king steps as `(files, ranks)` offsets.
const KING_STEPS: [(i8, i8); 8] = [
    (0, 1),
    (1, 1),
    (1, 0),
    (1, -1),
    (0, -1),
    (-1, -1),
    (-1, 0),
    (-1, 1),
];

/// The squares a knight on `sq` attacks.
pub(crate) fn knight_attacks(sq: Square) -> Bitboard {
    jumps(sq, &KNIGHT_JUMPS)
}

/// The squares a king on `sq` attacks.
pub(crate) fn king_attacks(sq: Square) -> Bitboard {
    jumps(sq, &KING_STEPS)
}

/// The squares a pawn of `color` on `sq` attacks: one rank toward the opponent, one file to either
/// side.
pub(crate) fn pawn_attacks(color: Color, sq: Square) -> Bitboard {
    let forward = match color {
        Color::White => 1,
        Color::Black => -1,
    };
    jumps(sq, &[(-1, forward), (1, forward)])
}

/// The squares a bishop on `sq` attacks when `occupied` holds the pieces of both sides.
pub(crate) fn bishop_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    rays(sq, occupied, &BISHOP_DIRECTIONS)
}

/// The squares a rook on `sq` attacks when `occupied` holds the pieces of both sides.
pub(crate) fn rook_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    rays(sq, occupied, &ROOK_DIRECTIONS)
}

/// The squares a queen on `sq` attacks: the union of bishop and rook attacks.
pub(crate) fn queen_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    bishop_attacks(sq, occupied) | rook_attacks(sq, occupied)
}

/// The squares reached from `sq` by each of `offsets` that stay on the board.
fn jumps(sq: Square, offsets: &[(i8, i8)]) -> Bitboard {
    offsets
        .iter()
        .filter_map(|&(df, dr)| sq.offset(df, dr))
        .fold(Bitboard::EMPTY, |set, target| {
            set | Bitboard::from_square(target)
        })
}

/// Walks each of `directions` from `sq`: every square on the way is attacked, and the walk stops
/// after the first occupied square or at the edge of the board.
fn rays(sq: Square, occupied: Bitboard, directions: &[(i8, i8)]) -> Bitboard {
    let mut attacks = Bitboard::EMPTY;
    for &(df, dr) in directions {
        let mut current = sq;
        while let Some(next) = current.offset(df, dr) {
            attacks |= Bitboard::from_square(next);
            if occupied.contains(next) {
                break;
            }
            current = next;
        }
    }
    attacks
}
