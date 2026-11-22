//! `SquareSet`: a set of squares over a private `u64` (ADR 0002). `forward` shifts every square one
//! rank toward the opponent; `fill_forward` is the pawn front span, the squares ahead on the same
//! file without the set itself; `adjacent_files` covers the whole files next to the occupied ones.
//! Only `beast-core` can convert to and from raw bits. Every method is `const`; the set operators
//! are trait impls.

use std::iter::FusedIterator;
use std::ops::{BitAnd, BitOr, Not};

use super::{Color, File, Rank, Square};

/// The a-file as a bit mask: bit `n` stands for the square with index `n`.
const FILE_A: u64 = 0x0101_0101_0101_0101;
/// The h-file as a bit mask.
const FILE_H: u64 = FILE_A << 7;
/// Rank 1 as a bit mask.
const RANK_1: u64 = 0xFF;

/// A set of squares with domain operations: set algebra, iteration and shifts toward the opponent.
///
/// To evaluation and search this is an ordinary set of squares; its bit mask is private, so the
/// board representation stays hidden (ADR 0002). Only `beast-core` can build one from raw bits.
/// The empty set is [`SquareSet::EMPTY`], which is also the [`Default`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
#[repr(transparent)]
pub struct SquareSet(u64);

impl SquareSet {
    /// The set without squares.
    pub const EMPTY: Self = Self(0);

    /// All eight squares of the file `f`.
    #[must_use]
    pub const fn file(f: File) -> Self {
        Self::from_bits(FILE_A << f.index())
    }

    /// All eight squares of the rank `r`.
    #[must_use]
    pub const fn rank(r: Rank) -> Self {
        Self::from_bits(RANK_1 << (8 * r.index()))
    }

    /// Whether `sq` belongs to the set.
    #[must_use]
    pub const fn contains(self, sq: Square) -> bool {
        (self.bits() >> sq.index()) & 1 != 0
    }

    /// The number of squares in the set, `0..=64`.
    ///
    /// There is no `is_empty`: the API follows design.md section 5, and emptiness is
    /// `set == SquareSet::EMPTY`.
    #[expect(
        clippy::len_without_is_empty,
        reason = "design.md section 5 fixes the SquareSet API; emptiness is `set == SquareSet::EMPTY`"
    )]
    #[must_use]
    pub const fn len(self) -> u32 {
        self.bits().count_ones()
    }

    /// The squares of the set in ascending index order: a1, b1, …, h8.
    ///
    /// The iterator knows its exact length, so collecting it allocates once.
    pub fn iter(self) -> impl Iterator<Item = Square> {
        Squares(self.bits())
    }

    /// Every square shifted one rank toward the opponent of `c`: up for White, down for Black.
    /// Squares on the opponent's back rank drop off the board.
    #[must_use]
    pub const fn forward(self, c: Color) -> Self {
        match c {
            Color::White => Self::from_bits(self.bits() << 8),
            Color::Black => Self::from_bits(self.bits() >> 8),
        }
    }

    /// The pawn front span ("shadow"): every square ahead of a square of the set on the same file,
    /// toward the opponent of `c`, not including the set itself.
    ///
    /// For a white pawn on e4 this is e5–e8. Passed pawns are defined with it: a pawn is passed
    /// when no enemy pawn stands in the span of its own and the adjacent files.
    #[must_use]
    pub const fn fill_forward(self, c: Color) -> Self {
        let mut span = self.forward(c).bits();
        match c {
            Color::White => {
                span |= span << 8;
                span |= span << 16;
                span |= span << 32;
            }
            Color::Black => {
                span |= span >> 8;
                span |= span >> 16;
                span |= span >> 32;
            }
        }
        Self::from_bits(span)
    }

    /// Every square of the files next to the files that hold a square of the set; whole files,
    /// all eight ranks.
    ///
    /// For a pawn on e4 this is the d- and f-files. Isolated pawns are defined with it: a pawn is
    /// isolated when no friendly pawn stands on the adjacent files.
    #[must_use]
    pub const fn adjacent_files(self) -> Self {
        let files = self.bits()
            | self.fill_forward(Color::White).bits()
            | self.fill_forward(Color::Black).bits();
        Self::from_bits(((files << 1) & !FILE_A) | ((files >> 1) & !FILE_H))
    }

    /// The set whose bit `n` stands for the square with index `n`.
    pub(crate) const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// The bit mask: bit `n` is set when the square with index `n` belongs to the set.
    pub(crate) const fn bits(self) -> u64 {
        self.0
    }
}

/// Intersection: the squares in both sets.
impl BitAnd for SquareSet {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self {
        Self::from_bits(self.bits() & rhs.bits())
    }
}

/// Union: the squares in either set.
impl BitOr for SquareSet {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self::from_bits(self.bits() | rhs.bits())
    }
}

/// Complement: every square of the board that is not in the set.
impl Not for SquareSet {
    type Output = Self;

    fn not(self) -> Self {
        Self::from_bits(!self.bits())
    }
}

/// The iterator behind [`SquareSet::iter`]: the remaining squares as a bit mask, lowest first.
#[derive(Clone, Debug)]
struct Squares(u64);

impl Iterator for Squares {
    type Item = Square;

    fn next(&mut self) -> Option<Square> {
        let square = Square::from_index(u8::try_from(self.0.trailing_zeros()).ok()?)?;
        self.0 &= self.0 - 1;
        Some(square)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.0.count_ones() as usize;
        (len, Some(len))
    }
}

/// The length is the number of bits left.
impl ExactSizeIterator for Squares {}

/// Once empty, the mask stays empty.
impl FusedIterator for Squares {}
