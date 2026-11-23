//! `Bitboard`: a raw 64-bit mask of squares with shifts, `pop_lsb`, and file, rank and diagonal
//! masks. It is the representation behind `SquareSet` and never leaves `beast-core`: code above
//! the Position API sees only `SquareSet`.

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Not};

use crate::types::{File, Rank, Square, SquareSet};

/// The a-file.
const FILE_A: u64 = 0x0101_0101_0101_0101;
/// The h-file.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "pawn move generation is the first user")
)]
const FILE_H: u64 = FILE_A << 7;
/// Rank 1.
const RANK_1: u64 = 0xff;
/// The a1–h8 diagonal.
const MAIN_DIAGONAL: u64 = 0x8040_2010_0804_0201;
/// The h1–a8 diagonal.
const MAIN_ANTI_DIAGONAL: u64 = 0x0102_0408_1020_4080;

/// A set of squares as a bit mask: bit `n` stands for the square with index `n` (a1 = 0, h8 = 63).
///
/// Unlike [`SquareSet`], the mask is open to layer 1, which builds and combines masks directly.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
#[repr(transparent)]
pub(crate) struct Bitboard(pub(crate) u64);

impl Bitboard {
    /// No squares.
    pub(crate) const EMPTY: Self = Self(0);

    /// The 32 dark squares, a1 among them.
    pub(crate) const DARK_SQUARES: Self = Self(0xaa55_aa55_aa55_aa55);

    /// The single square `sq`.
    pub(crate) const fn from_square(sq: Square) -> Self {
        Self(1 << sq.index())
    }

    /// All eight squares of the file `f`.
    pub(crate) const fn file(f: File) -> Self {
        Self(FILE_A << f.index())
    }

    /// All eight squares of the rank `r`.
    pub(crate) const fn rank(r: Rank) -> Self {
        Self(RANK_1 << (8 * r.index()))
    }

    /// The diagonal in the a1–h8 direction through `sq`.
    pub(crate) const fn diagonal(sq: Square) -> Self {
        let offset = sq.rank().index() as i32 - sq.file().index() as i32;
        Self::shift_ranks(MAIN_DIAGONAL, offset)
    }

    /// The diagonal in the h1–a8 direction through `sq`.
    pub(crate) const fn anti_diagonal(sq: Square) -> Self {
        let offset = sq.rank().index() as i32 + sq.file().index() as i32 - 7;
        Self::shift_ranks(MAIN_ANTI_DIAGONAL, offset)
    }

    /// The whole line through `a` and `b`: their file, rank, diagonal or anti-diagonal, edge to
    /// edge; empty when the squares are equal or not aligned.
    pub(crate) const fn line(a: Square, b: Square) -> Self {
        let (fa, ra) = (a.file().index(), a.rank().index());
        let (fb, rb) = (b.file().index(), b.rank().index());
        if a.index() == b.index() {
            Self::EMPTY
        } else if fa == fb {
            Self::file(a.file())
        } else if ra == rb {
            Self::rank(a.rank())
        } else if ra.wrapping_sub(fa) == rb.wrapping_sub(fb) {
            Self::diagonal(a)
        } else if ra + fa == rb + fb {
            Self::anti_diagonal(a)
        } else {
            Self::EMPTY
        }
    }

    /// The squares strictly between `a` and `b` on their common line; empty when the squares are
    /// adjacent, equal or not aligned.
    pub(crate) const fn between(a: Square, b: Square) -> Self {
        let (low, high) = if a.index() < b.index() {
            (a.index(), b.index())
        } else {
            (b.index(), a.index())
        };
        if low == high {
            return Self::EMPTY;
        }
        // Bits low + 1 ..= high - 1: below `high`, and not at or below `low`.
        let range = ((1 << high) - 1) & !((1 << low << 1) - 1);
        Self(Self::line(a, b).0 & range)
    }

    /// `mask` moved `ranks` ranks up (down when negative); squares that leave the board drop off.
    const fn shift_ranks(mask: u64, ranks: i32) -> Self {
        if ranks >= 0 {
            Self(mask << (8 * ranks))
        } else {
            Self(mask >> (-8 * ranks))
        }
    }

    /// Whether `sq` belongs to the set.
    pub(crate) const fn contains(self, sq: Square) -> bool {
        self.0 & (1 << sq.index()) != 0
    }

    /// Whether the set has no squares.
    pub(crate) const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The number of squares in the set.
    pub(crate) const fn count(self) -> u32 {
        self.0.count_ones()
    }

    /// Removes the square with the lowest index from the set and returns it; `None` when empty.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a non-empty mask has fewer than 64 trailing zeros"
    )]
    pub(crate) const fn pop_lsb(&mut self) -> Option<Square> {
        if self.0 == 0 {
            return None;
        }
        let square = Square::from_low_bits(self.0.trailing_zeros() as u8);
        self.0 &= self.0 - 1;
        Some(square)
    }

    /// Every square one rank up; rank 8 drops off.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "pawn move generation is the first user")
    )]
    pub(crate) const fn north(self) -> Self {
        Self(self.0 << 8)
    }

    /// Every square one rank down; rank 1 drops off.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "pawn move generation is the first user")
    )]
    pub(crate) const fn south(self) -> Self {
        Self(self.0 >> 8)
    }

    /// Every square one file right; the h-file drops off instead of wrapping to the a-file.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "pawn move generation is the first user")
    )]
    pub(crate) const fn east(self) -> Self {
        Self((self.0 << 1) & !FILE_A)
    }

    /// Every square one file left; the a-file drops off instead of wrapping to the h-file.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "pawn move generation is the first user")
    )]
    pub(crate) const fn west(self) -> Self {
        Self((self.0 >> 1) & !FILE_H)
    }

    /// The same squares as the public, opaque [`SquareSet`].
    pub(crate) const fn to_square_set(self) -> SquareSet {
        SquareSet::from_bits(self.0)
    }
}

/// Intersection.
impl BitAnd for Bitboard {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// Intersection in place.
impl BitAndAssign for Bitboard {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

/// Union.
impl BitOr for Bitboard {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// Union in place.
impl BitOrAssign for Bitboard {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Symmetric difference: the squares in exactly one of the sets. Toggles a piece in place.
impl BitXor for Bitboard {
    type Output = Self;

    fn bitxor(self, rhs: Self) -> Self {
        Self(self.0 ^ rhs.0)
    }
}

/// Symmetric difference in place.
impl BitXorAssign for Bitboard {
    fn bitxor_assign(&mut self, rhs: Self) {
        self.0 ^= rhs.0;
    }
}

/// Complement: every square not in the set.
impl Not for Bitboard {
    type Output = Self;

    fn not(self) -> Self {
        Self(!self.0)
    }
}

#[cfg(test)]
mod tests {
    //! Masks, shifts, `pop_lsb` and the conversion to `SquareSet`.

    use super::*;

    /// The square on `file` and `rank`.
    const fn sq(file: File, rank: Rank) -> Square {
        Square::from_coords(file, rank)
    }

    /// The set of the given squares.
    fn set(squares: &[Square]) -> Bitboard {
        squares
            .iter()
            .fold(Bitboard::EMPTY, |set, &sq| set | Bitboard::from_square(sq))
    }

    /// Every square of the board.
    fn squares() -> impl Iterator<Item = Square> {
        (0..64).filter_map(Square::from_index)
    }

    /// File, rank and diagonal masks hold exactly the squares on their line.
    #[test]
    fn line_masks() {
        for s in squares() {
            for other in squares() {
                let file_diff = i32::from(other.file().index()) - i32::from(s.file().index());
                let rank_diff = i32::from(other.rank().index()) - i32::from(s.rank().index());
                assert_eq!(Bitboard::file(s.file()).contains(other), file_diff == 0);
                assert_eq!(Bitboard::rank(s.rank()).contains(other), rank_diff == 0);
                assert_eq!(
                    Bitboard::diagonal(s).contains(other),
                    file_diff == rank_diff
                );
                assert_eq!(
                    Bitboard::anti_diagonal(s).contains(other),
                    file_diff == -rank_diff
                );
            }
        }
    }

    /// `line` and `between` agree with walking from one square toward the other with
    /// `Square::offset`, for every pair of squares.
    #[test]
    fn line_and_between_follow_the_walk() {
        for a in squares() {
            for b in squares() {
                let df = i8::try_from(i32::from(b.file().index()) - i32::from(a.file().index()))
                    .unwrap_or_default();
                let dr = i8::try_from(i32::from(b.rank().index()) - i32::from(a.rank().index()))
                    .unwrap_or_default();
                let aligned = a != b && (df == 0 || dr == 0 || df.abs() == dr.abs());
                let (mut between, mut line) = (Bitboard::EMPTY, Bitboard::EMPTY);
                if aligned {
                    let step = (df.signum(), dr.signum());
                    let mut walk = a.offset(step.0, step.1);
                    while let Some(sq) = walk.filter(|&sq| sq != b) {
                        between |= Bitboard::from_square(sq);
                        walk = sq.offset(step.0, step.1);
                    }
                    line = Bitboard::from_square(a);
                    for (sf, sr) in [step, (-step.0, -step.1)] {
                        let mut walk = a.offset(sf, sr);
                        while let Some(sq) = walk {
                            line |= Bitboard::from_square(sq);
                            walk = sq.offset(sf, sr);
                        }
                    }
                }
                assert_eq!(Bitboard::between(a, b), between, "between {a} and {b}");
                assert_eq!(Bitboard::line(a, b), line, "line through {a} and {b}");
            }
        }
    }

    /// The dark squares are those whose file and rank indices add up to an even number.
    #[test]
    fn dark_squares() {
        for sq in squares() {
            let even = (sq.file().index() + sq.rank().index()).is_multiple_of(2);
            assert_eq!(Bitboard::DARK_SQUARES.contains(sq), even, "{sq}");
        }
    }

    /// Shifts move one step and drop squares that would leave the board or wrap around.
    #[test]
    fn shifts_stop_at_the_edges() {
        let e4 = set(&[sq(File::E, Rank::R4)]);
        assert_eq!(e4.north(), set(&[sq(File::E, Rank::R5)]));
        assert_eq!(e4.south(), set(&[sq(File::E, Rank::R3)]));
        assert_eq!(e4.east(), set(&[sq(File::F, Rank::R4)]));
        assert_eq!(e4.west(), set(&[sq(File::D, Rank::R4)]));
        assert_eq!(Bitboard::file(File::H).east(), Bitboard::EMPTY);
        assert_eq!(Bitboard::file(File::A).west(), Bitboard::EMPTY);
        assert_eq!(Bitboard::rank(Rank::R8).north(), Bitboard::EMPTY);
        assert_eq!(Bitboard::rank(Rank::R1).south(), Bitboard::EMPTY);
    }

    /// `pop_lsb` yields the squares in ascending order and empties the set.
    #[test]
    fn pop_lsb_drains_in_order() {
        let mut board = set(&[
            sq(File::H, Rank::R8),
            sq(File::A, Rank::R1),
            sq(File::E, Rank::R4),
        ]);
        assert_eq!(board.count(), 3);
        assert_eq!(board.pop_lsb(), Some(sq(File::A, Rank::R1)));
        assert_eq!(board.pop_lsb(), Some(sq(File::E, Rank::R4)));
        assert_eq!(board.pop_lsb(), Some(sq(File::H, Rank::R8)));
        assert_eq!(board.pop_lsb(), None);
        assert!(board.is_empty());
    }

    /// The set operators follow the bit operations, and the conversion keeps the squares.
    #[test]
    fn operators_and_conversion() {
        let a = Bitboard::file(File::E);
        let b = Bitboard::rank(Rank::R4);
        assert_eq!((a & b), set(&[sq(File::E, Rank::R4)]));
        assert_eq!((a | b).count(), 15);
        assert_eq!((a ^ b).count(), 14);
        assert_eq!((!a).count(), 56);
        let mut c = a;
        c &= b;
        assert_eq!(c, a & b);
        c |= b;
        assert_eq!(c, b);
        c ^= b;
        assert!(c.is_empty());
        assert_eq!(a.to_square_set(), crate::types::SquareSet::file(File::E));
        assert_eq!(Bitboard::default(), Bitboard::EMPTY);
    }
}
