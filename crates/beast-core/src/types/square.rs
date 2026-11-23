//! Files a–h, ranks 1–8 and squares indexed `0..64` (a1 = 0, b1 = 1, …, h8 = 63). Constructors from
//! raw indices return `Option`; `Square::offset` returns `None` when the target falls off the board,
//! and `Square::flip_vertical` mirrors the rank (a1 <-> a8). Every function here is `const`.

use std::fmt::{self, Write as _};

/// A file (vertical line) of the board, from a to h.
///
/// The discriminant is the file index: `A = 0` … `H = 7`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum File {
    /// The a-file, index 0.
    A = 0,
    /// The b-file, index 1.
    B = 1,
    /// The c-file, index 2.
    C = 2,
    /// The d-file, index 3.
    D = 3,
    /// The e-file, index 4.
    E = 4,
    /// The f-file, index 5.
    F = 5,
    /// The g-file, index 6.
    G = 6,
    /// The h-file, index 7.
    H = 7,
}

impl File {
    /// Every file, indexed by its discriminant.
    pub(crate) const ALL: [Self; 8] = [
        Self::A,
        Self::B,
        Self::C,
        Self::D,
        Self::E,
        Self::F,
        Self::G,
        Self::H,
    ];

    /// The file with index `0..8` (a = 0, h = 7); `None` for any other index.
    #[must_use]
    pub const fn from_index(index: u8) -> Option<Self> {
        if index < 8 {
            Some(Self::ALL[index as usize])
        } else {
            None
        }
    }

    /// The index of the file: a = 0, h = 7.
    #[must_use]
    pub const fn index(self) -> u8 {
        self as u8
    }
}

/// The file letter: `a` to `h`.
impl fmt::Display for File {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_char(char::from(b'a' + self.index()))
    }
}

/// A rank (horizontal line) of the board, from 1 to 8.
///
/// The discriminant is the rank index: `R1 = 0` … `R8 = 7`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Rank {
    /// Rank 1, White's back rank, index 0.
    R1 = 0,
    /// Rank 2, index 1.
    R2 = 1,
    /// Rank 3, index 2.
    R3 = 2,
    /// Rank 4, index 3.
    R4 = 3,
    /// Rank 5, index 4.
    R5 = 4,
    /// Rank 6, index 5.
    R6 = 5,
    /// Rank 7, index 6.
    R7 = 6,
    /// Rank 8, Black's back rank, index 7.
    R8 = 7,
}

impl Rank {
    /// Every rank, indexed by its discriminant.
    pub(crate) const ALL: [Self; 8] = [
        Self::R1,
        Self::R2,
        Self::R3,
        Self::R4,
        Self::R5,
        Self::R6,
        Self::R7,
        Self::R8,
    ];

    /// The rank with index `0..8` (rank 1 = 0, rank 8 = 7); `None` for any other index.
    #[must_use]
    pub const fn from_index(index: u8) -> Option<Self> {
        if index < 8 {
            Some(Self::ALL[index as usize])
        } else {
            None
        }
    }

    /// The index of the rank: rank 1 = 0, rank 8 = 7.
    #[must_use]
    pub const fn index(self) -> u8 {
        self as u8
    }
}

/// The rank digit: `1` to `8`.
impl fmt::Display for Rank {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_char(char::from(b'1' + self.index()))
    }
}

/// A square of the board, indexed `0..64` rank by rank: a1 = 0, b1 = 1, …, h1 = 7, a2 = 8, …,
/// h8 = 63.
///
/// The index is private, so a `Square` cannot be confused with an arbitrary `u8`, and an index
/// outside `0..64` cannot be stored.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Square(u8);

impl Square {
    /// The square with index `0..64`; `None` for any other index.
    #[must_use]
    pub const fn from_index(index: u8) -> Option<Self> {
        if index < 64 { Some(Self(index)) } else { None }
    }

    /// The square whose index is the low six bits of `bits`; valid for any input. Used to decode
    /// packed values such as [`Move`](super::Move).
    pub(crate) const fn from_low_bits(bits: u8) -> Self {
        Self(bits & 0b11_1111)
    }

    /// The square at the intersection of `file` and `rank`.
    #[must_use]
    pub const fn from_coords(file: File, rank: Rank) -> Self {
        Self(rank.index() * 8 + file.index())
    }

    /// The index of the square, `0..64`.
    #[must_use]
    pub const fn index(self) -> u8 {
        self.0
    }

    /// The file of the square.
    #[must_use]
    pub const fn file(self) -> File {
        File::ALL[(self.0 % 8) as usize]
    }

    /// The rank of the square.
    #[must_use]
    pub const fn rank(self) -> Rank {
        Rank::ALL[(self.0 / 8) as usize]
    }

    /// The square `df` files to the right (toward h) and `dr` ranks up (toward rank 8); negative
    /// values go the other way. `None` if the target falls off the board.
    #[must_use]
    pub const fn offset(self, df: i8, dr: i8) -> Option<Self> {
        let (Some(file), Some(rank)) = (
            self.file().index().checked_add_signed(df),
            self.rank().index().checked_add_signed(dr),
        ) else {
            return None;
        };
        if file < 8 && rank < 8 {
            Some(Self(rank * 8 + file))
        } else {
            None
        }
    }

    /// The square on the same file with the rank mirrored: a1 <-> a8, e2 <-> e7. Used to look at
    /// the board from Black's side.
    #[must_use]
    pub const fn flip_vertical(self) -> Self {
        Self(self.0 ^ 0b11_1000)
    }
}

/// The algebraic name of the square: `a1` to `h8`.
impl fmt::Display for Square {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.file(), self.rank())
    }
}

#[cfg(test)]
mod tests {
    //! Square indexing, coordinates, offsets and names.

    use super::*;

    /// Every square, a1 to h8.
    fn squares() -> impl Iterator<Item = Square> {
        (0..64).filter_map(Square::from_index)
    }

    /// Indices outside the board are rejected.
    #[test]
    fn indices_are_bounded() {
        assert_eq!(squares().count(), 64);
        assert_eq!(Square::from_index(64), None);
        assert_eq!(File::from_index(8), None);
        assert_eq!(Rank::from_index(8), None);
    }

    /// File and rank of a square rebuild the same square; a1 is 0 and h8 is 63.
    #[test]
    fn coordinates_round_trip() {
        for sq in squares() {
            assert_eq!(Square::from_coords(sq.file(), sq.rank()), sq);
        }
        assert_eq!(Square::from_coords(File::A, Rank::R1).index(), 0);
        assert_eq!(Square::from_coords(File::H, Rank::R8).index(), 63);
    }

    /// Offsets move right and up for positive values and stop at the board edge.
    #[test]
    fn offset_stays_on_the_board() {
        let e4 = Square::from_coords(File::E, Rank::R4);
        assert_eq!(
            e4.offset(1, 2),
            Some(Square::from_coords(File::F, Rank::R6))
        );
        assert_eq!(
            e4.offset(-4, -3),
            Some(Square::from_coords(File::A, Rank::R1))
        );
        assert_eq!(e4.offset(4, 0), None);
        assert_eq!(e4.offset(0, -4), None);
        assert_eq!(e4.offset(i8::MIN, i8::MAX), None);
    }

    /// Flipping mirrors the rank, keeps the file, and undoes itself.
    #[test]
    fn flip_vertical_mirrors_the_rank() {
        for sq in squares() {
            let flipped = sq.flip_vertical();
            assert_eq!(flipped.file(), sq.file());
            assert_eq!(flipped.rank().index(), 7 - sq.rank().index());
            assert_eq!(flipped.flip_vertical(), sq);
        }
    }

    /// Squares print as `a1` … `h8`.
    #[test]
    fn names() {
        assert_eq!(Square::from_coords(File::A, Rank::R1).to_string(), "a1");
        assert_eq!(Square::from_coords(File::E, Rank::R4).to_string(), "e4");
        assert_eq!(Square::from_coords(File::H, Rank::R8).to_string(), "h8");
    }
}
