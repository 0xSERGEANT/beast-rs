//! Side color. `!c` gives the opponent; `forward_rank_delta` is the rank step toward the opponent:
//! `+1` for White, `-1` for Black.

use std::ops::Not;

/// The color of a side: who owns a piece and whose turn it is.
///
/// The discriminants are fixed (`White = 0`, `Black = 1`), so `color as usize` indexes per-color
/// arrays.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Color {
    /// The side that starts on ranks 1–2 and moves first.
    White = 0,
    /// The side that starts on ranks 7–8.
    Black = 1,
}

impl Color {
    /// The rank step toward the opponent: `+1` for White, `-1` for Black.
    ///
    /// Pawns of this color advance by this many ranks per step.
    #[must_use]
    pub const fn forward_rank_delta(self) -> i8 {
        match self {
            Self::White => 1,
            Self::Black => -1,
        }
    }
}

/// The opponent: `!Color::White == Color::Black` and vice versa.
impl Not for Color {
    type Output = Self;

    fn not(self) -> Self {
        match self {
            Self::White => Self::Black,
            Self::Black => Self::White,
        }
    }
}
