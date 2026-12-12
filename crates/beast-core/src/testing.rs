//! Helpers shared by the unit tests of `beast-core`: every square and every file, a square by its
//! file and rank or by its name, a position from a FEN the test knows to be valid, the standard
//! test position Kiwipete, and a ply. There is one copy of each, so a stricter check in a helper
//! applies to every test that uses it.

use crate::position::Position;
use crate::types::{File, Ply, Rank, Square};

/// Kiwipete, a standard perft position with every kind of move: castling both ways, en passant,
/// promotions, pins and checks.
pub(crate) const KIWIPETE: &str =
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";

/// Every square of the board, a1 to h8.
pub(crate) fn squares() -> impl Iterator<Item = Square> {
    (0..64).filter_map(Square::from_index)
}

/// Every file, a to h.
pub(crate) fn files() -> impl Iterator<Item = File> {
    (0..8).filter_map(File::from_index)
}

/// The square on `file` and `rank`.
pub(crate) const fn at(file: File, rank: Rank) -> Square {
    Square::from_coords(file, rank)
}

/// The square named like `e4`; panics on any other text.
pub(crate) fn sq(name: &str) -> Square {
    let bytes = name.as_bytes();
    let file = bytes
        .first()
        .and_then(|b| File::from_index(b.wrapping_sub(b'a')));
    let rank = bytes
        .get(1)
        .and_then(|b| Rank::from_index(b.wrapping_sub(b'1')));
    match (file, rank, name.len()) {
        (Some(file), Some(rank), 2) => Square::from_coords(file, rank),
        _ => panic!("bad square {name:?}"),
    }
}

/// The position of `fen`, which the test knows to be valid; panics with the FEN and the error
/// otherwise.
pub(crate) fn position(fen: &str) -> Position {
    Position::from_fen(fen).unwrap_or_else(|err| panic!("{fen}: {err}"))
}

/// The ply `n`; panics if `n` is beyond [`Ply::MAX`].
pub(crate) fn ply(n: u16) -> Ply {
    Ply::new(n).unwrap_or_else(|| panic!("ply {n} is beyond Ply::MAX"))
}

#[cfg(test)]
mod tests {
    //! The helpers themselves: square names, the square order and the ply bound.

    use super::*;

    /// Square names read back as the squares that print them, and nothing else is a name.
    #[test]
    fn square_names() {
        for square in squares() {
            assert_eq!(sq(&square.to_string()), square);
            assert_eq!(at(square.file(), square.rank()), square);
        }
        assert_eq!(squares().count(), 64);
        assert_eq!(files().count(), 8);
        for bad in ["", "e", "e9", "i1", "e44", "E4"] {
            assert!(std::panic::catch_unwind(|| sq(bad)).is_err(), "{bad:?}");
        }
    }

    /// `ply` accepts exactly the plies up to `Ply::MAX`.
    #[test]
    fn plies() {
        assert_eq!(ply(Ply::MAX.get()), Ply::MAX);
        assert!(std::panic::catch_unwind(|| ply(Ply::MAX.get() + 1)).is_err());
    }
}
