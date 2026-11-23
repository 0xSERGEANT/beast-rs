//! Zobrist keys: random 64-bit numbers for pieces on squares, castling rights, the en passant
//! file and the side to move. The key of a position is the XOR of the keys of everything in it,
//! so a move updates it with a few XORs. The keys come from `build.rs` with a fixed seed and are
//! included from `OUT_DIR`.

use crate::types::{CastlingRights, File, Piece, Square};

include!(concat!(env!("OUT_DIR"), "/zobrist.rs"));

/// The key of `piece` standing on `sq`.
pub(crate) fn piece(piece: Piece, sq: Square) -> u64 {
    PIECE_KEYS[piece as usize][usize::from(sq.index())]
}

/// The key of a set of castling rights: the XOR of the keys of the rights it holds, so removing
/// one right is `castling(before) ^ castling(after)`. No rights have the key 0.
pub(crate) fn castling(rights: CastlingRights) -> u64 {
    CASTLING_KEYS[usize::from(rights.bits())]
}

/// The key of an en passant square on `file`.
pub(crate) fn en_passant(file: File) -> u64 {
    EN_PASSANT_KEYS[usize::from(file.index())]
}

/// The key added to the position key when Black is to move.
pub(crate) const fn side() -> u64 {
    SIDE_KEY
}

#[cfg(test)]
mod tests {
    //! Distinct keys, the castling combinations, and the included keys against the generator.

    use std::collections::HashSet;

    use super::*;
    use crate::generator;
    use crate::types::{Color, PieceKind, Side};

    /// Every square of the board.
    fn squares() -> impl Iterator<Item = Square> {
        (0..64).filter_map(Square::from_index)
    }

    /// Every piece.
    fn pieces() -> impl Iterator<Item = Piece> {
        [Color::White, Color::Black].into_iter().flat_map(|color| {
            [
                PieceKind::Pawn,
                PieceKind::Knight,
                PieceKind::Bishop,
                PieceKind::Rook,
                PieceKind::Queen,
                PieceKind::King,
            ]
            .map(|kind| Piece::new(color, kind))
        })
    }

    /// Every file.
    fn files() -> impl Iterator<Item = File> {
        (0..8).filter_map(File::from_index)
    }

    /// Every castling right as a color and a side.
    const RIGHTS: [(Color, Side); 4] = [
        (Color::White, Side::King),
        (Color::White, Side::Queen),
        (Color::Black, Side::King),
        (Color::Black, Side::Queen),
    ];

    /// The four sets that each hold a single right, in the order of [`RIGHTS`].
    fn single_rights() -> [CastlingRights; 4] {
        RIGHTS.map(|kept| {
            let mut rights = CastlingRights::ALL;
            for (color, side) in RIGHTS.into_iter().filter(|&right| right != kept) {
                rights.remove(color, side);
            }
            rights
        })
    }

    /// The piece, single-right, en passant and side keys are all non-zero and distinct.
    #[test]
    fn base_keys_are_distinct() {
        let mut keys: Vec<u64> = pieces()
            .flat_map(|piece| squares().map(move |sq| super::piece(piece, sq)))
            .collect();
        keys.extend(single_rights().map(castling));
        keys.extend(files().map(en_passant));
        keys.push(side());
        assert_eq!(keys.len(), 12 * 64 + 4 + 8 + 1);
        assert!(keys.iter().all(|&key| key != 0));
        assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len());
    }

    /// A combination of rights has the XOR of its rights' keys; no rights have the key 0.
    #[test]
    fn castling_keys_combine_by_xor() {
        assert_eq!(castling(CastlingRights::NONE), 0);
        let all = single_rights()
            .into_iter()
            .fold(0, |key, rights| key ^ castling(rights));
        assert_eq!(castling(CastlingRights::ALL), all);
        let mut rights = CastlingRights::ALL;
        rights.remove(Color::White, Side::King);
        let white_king = single_rights()[0];
        assert_eq!(
            castling(CastlingRights::ALL) ^ castling(rights),
            castling(white_king)
        );
    }

    /// The keys included from `OUT_DIR` are exactly what the generator produces.
    #[test]
    fn included_keys_match_the_generator() {
        let keys = &generator::cached().zobrist;
        assert_eq!(PIECE_KEYS, keys.pieces);
        assert_eq!(CASTLING_KEYS, keys.castling);
        assert_eq!(EN_PASSANT_KEYS, keys.en_passant);
        assert_eq!(SIDE_KEY, keys.side);
    }
}
