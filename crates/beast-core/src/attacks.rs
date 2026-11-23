//! Attack sets: knight, king and pawn attacks from lookup tables, bishop and rook attacks through
//! magic bitboards (ADR 0004). The tables come from `build.rs`, which writes them into `OUT_DIR`
//! with the generator in `generator.rs`; this module includes them and looks them up.
//!
//! The submodule `reference` computes the same sets by walking rays; it exists only in tests and
//! behind the `reference` feature, and the tests compare both implementations.

#[cfg(any(test, feature = "reference"))]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "outside tests nothing calls the reference yet")
)]
pub(crate) mod reference;

use crate::bitboard::Bitboard;
use crate::types::{Color, Square};

/// The magic multiplication data of one square: `((occupied & mask) * multiplier) >> shift` indexes
/// [`SLIDER_ATTACKS`] from `offset` on.
struct Magic {
    /// The squares whose occupancy changes the attack set.
    mask: u64,
    /// The magic number that maps every occupancy of `mask` to its own table index.
    multiplier: u64,
    /// `64 - mask.count_ones()`.
    shift: u32,
    /// The index of the square's first entry in [`SLIDER_ATTACKS`].
    offset: usize,
}

include!(concat!(env!("OUT_DIR"), "/attacks.rs"));

/// The squares a knight on `sq` attacks.
pub(crate) fn knight_attacks(sq: Square) -> Bitboard {
    Bitboard(KNIGHT_ATTACKS[usize::from(sq.index())])
}

/// The squares a king on `sq` attacks.
pub(crate) fn king_attacks(sq: Square) -> Bitboard {
    Bitboard(KING_ATTACKS[usize::from(sq.index())])
}

/// The squares a pawn of `color` on `sq` attacks: the two diagonal squares ahead of it.
pub(crate) fn pawn_attacks(color: Color, sq: Square) -> Bitboard {
    Bitboard(PAWN_ATTACKS[color as usize][usize::from(sq.index())])
}

/// The squares a bishop on `sq` attacks when `occupied` holds the pieces of both sides: each
/// diagonal up to and including the first occupied square.
pub(crate) fn bishop_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    slider_attacks(&BISHOP_MAGICS, sq, occupied)
}

/// The squares a rook on `sq` attacks when `occupied` holds the pieces of both sides: each file and
/// rank ray up to and including the first occupied square.
pub(crate) fn rook_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    slider_attacks(&ROOK_MAGICS, sq, occupied)
}

/// The squares a queen on `sq` attacks: the union of bishop and rook attacks.
pub(crate) fn queen_attacks(sq: Square, occupied: Bitboard) -> Bitboard {
    bishop_attacks(sq, occupied) | rook_attacks(sq, occupied)
}

/// The magic lookup shared by bishops and rooks.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the shift leaves at most 12 bits, which fit in usize"
)]
fn slider_attacks(magics: &[Magic; 64], sq: Square, occupied: Bitboard) -> Bitboard {
    let entry = &magics[usize::from(sq.index())];
    let index = ((occupied.0 & entry.mask).wrapping_mul(entry.multiplier) >> entry.shift) as usize;
    Bitboard(SLIDER_ATTACKS[entry.offset + index])
}

#[cfg(test)]
mod tests {
    //! Attack sets on hand-picked squares, the included tables against a fresh generation, and the
    //! table lookups against the ray walk of [`reference`] on every square.

    use proptest::prelude::*;

    use super::*;
    use crate::generator;
    use crate::types::{File, Rank};

    /// Every square of the board, a1 to h8.
    fn squares() -> impl Iterator<Item = Square> {
        (0..64).filter_map(Square::from_index)
    }

    /// Asserts that bishop, rook and queen attacks from every square agree with [`reference`] on
    /// `occupied`.
    fn assert_sliders_match(occupied: Bitboard) {
        for sq in squares() {
            assert_eq!(
                bishop_attacks(sq, occupied),
                reference::bishop_attacks(sq, occupied),
                "bishop on {sq}, occupied {:#018x}",
                occupied.0
            );
            assert_eq!(
                rook_attacks(sq, occupied),
                reference::rook_attacks(sq, occupied),
                "rook on {sq}, occupied {:#018x}",
                occupied.0
            );
            assert_eq!(
                queen_attacks(sq, occupied),
                reference::queen_attacks(sq, occupied),
                "queen on {sq}, occupied {:#018x}",
                occupied.0
            );
        }
    }

    /// Occupancies of two densities: uniform random bits (about half the board occupied, so rays
    /// stop early) and the AND of three such words (about an eighth occupied, so rays run long).
    fn occupancy() -> impl Strategy<Value = Bitboard> {
        prop_oneof![
            any::<u64>(),
            any::<(u64, u64, u64)>().prop_map(|(a, b, c)| a & b & c),
        ]
        .prop_map(Bitboard)
    }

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

    /// A knight in the corner attacks two squares, in the center eight.
    #[test]
    fn knight() {
        let a1 = knight_attacks(sq(File::A, Rank::R1));
        assert_eq!(a1, set(&[sq(File::B, Rank::R3), sq(File::C, Rank::R2)]));
        assert_eq!(knight_attacks(sq(File::E, Rank::R4)).count(), 8);
    }

    /// A king in the corner attacks three squares, in the center eight.
    #[test]
    fn king() {
        assert_eq!(king_attacks(sq(File::H, Rank::R8)).count(), 3);
        assert_eq!(king_attacks(sq(File::E, Rank::R4)).count(), 8);
    }

    /// Pawns attack diagonally forward; an edge pawn attacks one square.
    #[test]
    fn pawn() {
        let white = pawn_attacks(Color::White, sq(File::E, Rank::R4));
        let black = pawn_attacks(Color::Black, sq(File::E, Rank::R4));
        assert_eq!(white, set(&[sq(File::D, Rank::R5), sq(File::F, Rank::R5)]));
        assert_eq!(black, set(&[sq(File::D, Rank::R3), sq(File::F, Rank::R3)]));
        assert_eq!(pawn_attacks(Color::White, sq(File::A, Rank::R2)).count(), 1);
    }

    /// Sliders on an empty board reach the edges; blockers stop a ray and are attacked.
    #[test]
    fn sliders() {
        let d4 = sq(File::D, Rank::R4);
        assert_eq!(rook_attacks(d4, Bitboard::EMPTY).count(), 14);
        assert_eq!(bishop_attacks(d4, Bitboard::EMPTY).count(), 13);
        assert_eq!(queen_attacks(d4, Bitboard::EMPTY).count(), 27);
        let blockers = set(&[
            sq(File::D, Rank::R6),
            sq(File::F, Rank::R4),
            sq(File::B, Rank::R2),
        ]);
        let rook = rook_attacks(d4, blockers);
        assert!(rook.contains(sq(File::D, Rank::R6)) && !rook.contains(sq(File::D, Rank::R7)));
        assert!(rook.contains(sq(File::F, Rank::R4)) && !rook.contains(sq(File::G, Rank::R4)));
        let bishop = bishop_attacks(d4, blockers);
        assert!(bishop.contains(sq(File::B, Rank::R2)) && !bishop.contains(sq(File::A, Rank::R1)));
    }

    /// The tables included from `OUT_DIR` are exactly what the generator produces.
    #[test]
    fn included_tables_match_the_generator() {
        let tables = generator::cached();
        assert_eq!(SLIDER_ATTACKS.as_slice(), tables.slider_attacks.as_slice());
        assert_eq!(KNIGHT_ATTACKS, tables.knight_attacks);
        assert_eq!(KING_ATTACKS, tables.king_attacks);
        assert_eq!(PAWN_ATTACKS, tables.pawn_attacks);
        for (magics, generated) in [
            (&BISHOP_MAGICS, &tables.bishop_magics),
            (&ROOK_MAGICS, &tables.rook_magics),
        ] {
            for (magic, entry) in magics.iter().zip(generated) {
                assert_eq!(
                    (magic.mask, magic.multiplier, magic.shift, magic.offset),
                    (entry.mask, entry.magic, entry.shift, entry.offset)
                );
            }
        }
    }

    /// Knight, king and pawn tables agree with [`reference`] on every square.
    #[test]
    fn leapers_match_the_reference() {
        for sq in squares() {
            assert_eq!(
                knight_attacks(sq),
                reference::knight_attacks(sq),
                "knight on {sq}"
            );
            assert_eq!(
                king_attacks(sq),
                reference::king_attacks(sq),
                "king on {sq}"
            );
            for color in [Color::White, Color::Black] {
                assert_eq!(
                    pawn_attacks(color, sq),
                    reference::pawn_attacks(color, sq),
                    "{color:?} pawn on {sq}"
                );
            }
        }
    }

    /// Slider lookups agree with [`reference`] on the extreme boards, which random occupancies
    /// almost never produce: empty and full.
    #[test]
    fn sliders_match_the_reference_on_empty_and_full_boards() {
        assert_sliders_match(Bitboard::EMPTY);
        assert_sliders_match(!Bitboard::EMPTY);
    }

    proptest! {
        #![proptest_config(crate::types::proptest::config())]

        /// Magic lookups agree with [`reference`] on random occupancies, for every square.
        #[test]
        fn sliders_match_the_reference(occupied in occupancy()) {
            assert_sliders_match(occupied);
        }
    }
}
