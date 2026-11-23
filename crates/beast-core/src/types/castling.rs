//! Castling rights: one bit per color and side (`Side::King` for O-O, `Side::Queen` for O-O-O).

use super::Color;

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

#[cfg(test)]
mod tests {
    //! Setting and removing individual castling rights.

    use super::*;

    /// Every color and side.
    const RIGHTS: [(Color, Side); 4] = [
        (Color::White, Side::King),
        (Color::White, Side::Queen),
        (Color::Black, Side::King),
        (Color::Black, Side::Queen),
    ];

    /// `ALL` has every right, `NONE` and the default have none.
    #[test]
    fn all_and_none() {
        for (color, side) in RIGHTS {
            assert!(CastlingRights::ALL.has(color, side));
            assert!(!CastlingRights::NONE.has(color, side));
        }
        assert_eq!(CastlingRights::default(), CastlingRights::NONE);
    }

    /// Removing one right leaves the other three, and removing it again changes nothing.
    #[test]
    fn remove_takes_one_right() {
        for removed in RIGHTS {
            let mut rights = CastlingRights::ALL;
            rights.remove(removed.0, removed.1);
            let after_first = rights;
            rights.remove(removed.0, removed.1);
            assert_eq!(rights, after_first);
            for (color, side) in RIGHTS {
                assert_eq!(rights.has(color, side), (color, side) != removed);
            }
        }
    }
}
