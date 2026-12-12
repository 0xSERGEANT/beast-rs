//! Castling rights: one bit per color and side (`Side::King` for O-O, `Side::Queen` for O-O-O),
//! and [`CastlingPath`], the one table of the squares that castling uses: where the king and the
//! rook start and end, which squares must be empty and which must not be attacked. The FEN parser,
//! the rules of a valid position, the move generator and make/unmake all read it.

use super::{Color, File, Rank, Square, SquareSet};

/// The side of the board a king castles toward.
///
/// The discriminants are fixed (`King = 0`, `Queen = 1`); with [`Color`] they select the bit of a
/// right in [`CastlingRights`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Side {
    /// Short castling, O-O: toward the rook on the h-file.
    King = 0,
    /// Long castling, O-O-O: toward the rook on the a-file.
    Queen = 1,
}

/// The castling rights that are still available, one bit per [`Color`] and [`Side`].
///
/// A right only says that neither the king nor that rook has moved; whether castling is legal in a
/// given position is decided by the position.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
#[repr(transparent)]
pub struct CastlingRights(u8);

impl CastlingRights {
    /// Every right by color and side, in the order of their bits: White O-O, White O-O-O, Black
    /// O-O, Black O-O-O.
    pub(crate) const EACH: [(Color, Side); 4] = [
        (Color::White, Side::King),
        (Color::White, Side::Queen),
        (Color::Black, Side::King),
        (Color::Black, Side::Queen),
    ];

    /// No castling rights; also the [`Default`].
    pub const NONE: Self = Self(0);
    /// All four rights, as in the starting position.
    pub const ALL: Self = Self(0b1111);

    /// Whether `color` may still castle toward `side`.
    #[must_use]
    pub const fn has(self, color: Color, side: Side) -> bool {
        self.0 & Self::bit(color, side) != 0
    }

    /// Takes away the right of `color` to castle toward `side`. Removing a right that is already
    /// gone does nothing.
    pub const fn remove(&mut self, color: Color, side: Side) {
        self.0 &= !Self::bit(color, side);
    }

    /// The rights as four bits, `0..16`: the index of their Zobrist key.
    pub(crate) const fn bits(self) -> u8 {
        self.0
    }

    /// The bit of one right: White O-O, White O-O-O, Black O-O, Black O-O-O from bit 0 up.
    const fn bit(color: Color, side: Side) -> u8 {
        1 << (color as u8 * 2 + side as u8)
    }
}

/// The squares of one castling move, for one color and side.
///
/// The rules follow Article 3.8.2 of the FIDE Laws of Chess (ADR 0027): the squares between the
/// king and the rook are empty, and the king is not in check and neither passes nor lands on an
/// attacked square. Whether the king is in check is a property of the position, so `safe` holds
/// only the squares the king passes and lands on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct CastlingPath {
    /// The color that castles.
    pub(crate) color: Color,
    /// The side it castles toward.
    pub(crate) side: Side,
    /// The square of the king before castling.
    pub(crate) king_from: Square,
    /// The square of the king after castling.
    pub(crate) king_to: Square,
    /// The square of the rook before castling.
    pub(crate) rook_from: Square,
    /// The square of the rook after castling.
    pub(crate) rook_to: Square,
    /// The squares between the king and the rook, which must be empty.
    pub(crate) empty: SquareSet,
    /// The squares the king passes and lands on, which must not be attacked.
    pub(crate) safe: SquareSet,
}

/// The four castling moves, in the order of [`CastlingRights::EACH`]: the only table of their
/// squares.
const PATHS: [CastlingPath; 4] = [
    CastlingPath::new(CastlingRights::EACH[0]),
    CastlingPath::new(CastlingRights::EACH[1]),
    CastlingPath::new(CastlingRights::EACH[2]),
    CastlingPath::new(CastlingRights::EACH[3]),
];

impl CastlingPath {
    /// Every castling move, in the order of [`CastlingRights::EACH`].
    pub(crate) const ALL: [Self; 4] = PATHS;

    /// The castling move of `color` toward `side`.
    pub(crate) const fn of(color: Color, side: Side) -> Self {
        PATHS[color as usize * 2 + side as usize]
    }

    /// The castling move whose king ends on `king_to`; `None` unless `king_to` is c1, g1, c8 or g8.
    pub(crate) fn ending_on(king_to: Square) -> Option<Self> {
        PATHS.into_iter().find(|path| path.king_to == king_to)
    }

    /// The squares of castling for one right, on the first rank of its color: the king goes from
    /// the e-file two files toward the rook, and the rook lands on the file the king passes.
    const fn new((color, side): (Color, Side)) -> Self {
        let rank = match color {
            Color::White => Rank::R1,
            Color::Black => Rank::R8,
        };
        let (king_to, rook_from, rook_to, empty, safe): (_, _, _, &[File], &[File]) = match side {
            Side::King => (
                File::G,
                File::H,
                File::F,
                &[File::F, File::G],
                &[File::F, File::G],
            ),
            Side::Queen => (
                File::C,
                File::A,
                File::D,
                &[File::B, File::C, File::D],
                &[File::C, File::D],
            ),
        };
        Self {
            color,
            side,
            king_from: Square::from_coords(File::E, rank),
            king_to: Square::from_coords(king_to, rank),
            rook_from: Square::from_coords(rook_from, rank),
            rook_to: Square::from_coords(rook_to, rank),
            empty: on_rank(empty, rank),
            safe: on_rank(safe, rank),
        }
    }
}

/// The squares of `files` on `rank`.
const fn on_rank(files: &[File], rank: Rank) -> SquareSet {
    let mut bits = 0;
    let mut index = 0;
    while index < files.len() {
        bits |= 1 << Square::from_coords(files[index], rank).index();
        index += 1;
    }
    SquareSet::from_bits(bits)
}

#[cfg(test)]
mod tests {
    //! Setting and removing individual castling rights, and the squares of the four castling
    //! moves.

    use super::*;
    use crate::testing::squares;

    /// The four castling moves as the FIDE Laws describe them: king, rook, the squares that must
    /// be empty, and the squares that must not be attacked.
    #[test]
    fn paths() {
        let describe = |path: CastlingPath| {
            let squares = |set: SquareSet| {
                set.iter()
                    .map(|sq| sq.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            };
            format!(
                "{}{} {}{} {} {}",
                path.king_from,
                path.king_to,
                path.rook_from,
                path.rook_to,
                squares(path.empty),
                squares(path.safe)
            )
        };
        let described: Vec<_> = CastlingPath::ALL.into_iter().map(describe).collect();
        assert_eq!(
            described,
            [
                "e1g1 h1f1 f1,g1 f1,g1",
                "e1c1 a1d1 b1,c1,d1 c1,d1",
                "e8g8 h8f8 f8,g8 f8,g8",
                "e8c8 a8d8 b8,c8,d8 c8,d8",
            ]
        );
        for (path, (color, side)) in CastlingPath::ALL.into_iter().zip(CastlingRights::EACH) {
            assert_eq!((path.color, path.side), (color, side));
            assert_eq!(CastlingPath::of(color, side), path);
            assert_eq!(CastlingPath::ending_on(path.king_to), Some(path));
        }
    }

    /// The same squares stated another way: `empty` is every square strictly between king and
    /// rook, `safe` every square from the king's next square to its target, and the rook lands on
    /// the square the king passes.
    #[test]
    fn paths_follow_from_king_and_rook() {
        let between = |a: Square, b: Square| {
            let (low, high) = (a.index().min(b.index()), a.index().max(b.index()));
            (low + 1..high)
                .filter_map(Square::from_index)
                .collect::<Vec<_>>()
        };
        for path in CastlingPath::ALL {
            let empty: Vec<_> = path.empty.iter().collect();
            assert_eq!(empty, between(path.king_from, path.rook_from));
            let mut safe = between(path.king_from, path.king_to);
            safe.push(path.king_to);
            safe.sort_by_key(|sq| sq.index());
            assert_eq!(path.safe.iter().collect::<Vec<_>>(), safe);
            assert_eq!(between(path.king_from, path.king_to), [path.rook_to]);
        }
        for sq in squares() {
            let ends = CastlingPath::ALL.iter().any(|path| path.king_to == sq);
            assert_eq!(CastlingPath::ending_on(sq).is_some(), ends);
        }
    }

    /// `ALL` has every right, `NONE` and the default have none.
    #[test]
    fn all_and_none() {
        for (color, side) in CastlingRights::EACH {
            assert!(CastlingRights::ALL.has(color, side));
            assert!(!CastlingRights::NONE.has(color, side));
        }
        assert_eq!(CastlingRights::default(), CastlingRights::NONE);
    }

    /// Removing one right leaves the other three, and removing it again changes nothing.
    #[test]
    fn remove_takes_one_right() {
        for removed in CastlingRights::EACH {
            let mut rights = CastlingRights::ALL;
            rights.remove(removed.0, removed.1);
            let after_first = rights;
            rights.remove(removed.0, removed.1);
            assert_eq!(rights, after_first);
            for (color, side) in CastlingRights::EACH {
                assert_eq!(rights.has(color, side), (color, side) != removed);
            }
        }
    }
}
