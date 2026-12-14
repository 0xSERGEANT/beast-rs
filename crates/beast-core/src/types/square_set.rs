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

#[cfg(test)]
mod tests {
    //! Algebraic properties of `SquareSet` checked with proptest under a fixed seed, and the domain
    //! shifts on hand-picked squares.

    use proptest::prelude::*;

    use super::*;
    use crate::testing::{at, squares};

    /// Any set of squares.
    fn any_set() -> impl Strategy<Value = SquareSet> {
        any::<u64>().prop_map(SquareSet::from_bits)
    }

    /// The set of the given squares.
    fn set(squares: &[Square]) -> SquareSet {
        SquareSet::from_bits(squares.iter().fold(0, |bits, sq| bits | 1 << sq.index()))
    }

    proptest! {
        #![proptest_config(crate::test_support::config())]

        /// `&` and `|` are associative.
        #[test]
        fn and_or_are_associative(a in any_set(), b in any_set(), c in any_set()) {
            prop_assert_eq!((a & b) & c, a & (b & c));
            prop_assert_eq!((a | b) | c, a | (b | c));
        }

        /// De Morgan's laws: `!(a & b) == !a | !b` and `!(a | b) == !a & !b`.
        #[test]
        fn de_morgan_laws_hold(a in any_set(), b in any_set()) {
            prop_assert_eq!(!(a & b), !a | !b);
            prop_assert_eq!(!(a | b), !a & !b);
        }

        /// `len` equals the number of squares `iter` yields, and `size_hint` is exact.
        #[test]
        fn len_matches_iteration(a in any_set()) {
            prop_assert_eq!(a.len() as usize, a.iter().count());
            prop_assert_eq!(a.iter().size_hint(), (a.len() as usize, Some(a.len() as usize)));
        }

        /// `iter` yields exactly the members, in ascending order.
        #[test]
        fn iteration_yields_members_in_order(a in any_set()) {
            let yielded: Vec<Square> = a.iter().collect();
            let members: Vec<Square> = squares().filter(|&sq| a.contains(sq)).collect();
            prop_assert_eq!(yielded, members);
        }

        /// The complement holds exactly the squares the set does not.
        #[test]
        fn complement_flips_membership(a in any_set()) {
            for sq in squares() {
                prop_assert_eq!((!a).contains(sq), !a.contains(sq));
            }
        }

        /// Moving forward for White and back for Black restores a set without rank 8 squares.
        #[test]
        fn forward_round_trips_below_the_last_rank(a in any_set()) {
            let a = a & !SquareSet::rank(Rank::R8);
            prop_assert_eq!(a.forward(Color::White).forward(Color::Black), a);
        }
    }

    /// Files and ranks hold their eight squares.
    #[test]
    fn files_and_ranks_hold_eight_squares() {
        assert_eq!(SquareSet::file(File::C).len(), 8);
        assert!(
            SquareSet::file(File::C)
                .iter()
                .all(|sq| sq.file() == File::C)
        );
        assert_eq!(SquareSet::rank(Rank::R5).len(), 8);
        assert!(
            SquareSet::rank(Rank::R5)
                .iter()
                .all(|sq| sq.rank() == Rank::R5)
        );
        assert_eq!(SquareSet::EMPTY.len(), 0);
        assert_eq!(SquareSet::default(), SquareSet::EMPTY);
    }

    /// Pawns move up for White and down for Black; the last rank drops off.
    #[test]
    fn forward_shifts_toward_the_opponent() {
        let e4 = set(&[at(File::E, Rank::R4)]);
        assert_eq!(e4.forward(Color::White), set(&[at(File::E, Rank::R5)]));
        assert_eq!(e4.forward(Color::Black), set(&[at(File::E, Rank::R3)]));
        assert_eq!(
            SquareSet::rank(Rank::R8).forward(Color::White),
            SquareSet::EMPTY
        );
    }

    /// The front span of e4 is e5–e8 for White and e1–e3 for Black.
    #[test]
    fn fill_forward_is_the_front_span() {
        let e4 = set(&[at(File::E, Rank::R4)]);
        let ahead = [Rank::R5, Rank::R6, Rank::R7, Rank::R8].map(|rank| at(File::E, rank));
        let behind = [Rank::R1, Rank::R2, Rank::R3].map(|rank| at(File::E, rank));
        assert_eq!(e4.fill_forward(Color::White), set(&ahead));
        assert_eq!(e4.fill_forward(Color::Black), set(&behind));
    }

    /// The files next to e are d and f; next to a only b; next to h only g.
    #[test]
    fn adjacent_files_cover_whole_neighbouring_files() {
        let e4 = set(&[at(File::E, Rank::R4)]);
        assert_eq!(
            e4.adjacent_files(),
            SquareSet::file(File::D) | SquareSet::file(File::F)
        );
        assert_eq!(
            set(&[at(File::A, Rank::R2)]).adjacent_files(),
            SquareSet::file(File::B)
        );
        // Doubled pawns: the fills from e2 and e6 overlap, and the files stay whole.
        assert_eq!(
            set(&[at(File::E, Rank::R2), at(File::E, Rank::R6)]).adjacent_files(),
            SquareSet::file(File::D) | SquareSet::file(File::F)
        );
        assert_eq!(
            set(&[at(File::H, Rank::R7)]).adjacent_files(),
            SquareSet::file(File::G)
        );
    }
}
