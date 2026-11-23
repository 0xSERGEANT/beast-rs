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

#[cfg(test)]
mod tests {
    //! The opponent and the forward direction of each color.

    use super::*;

    /// `!` swaps the colors and undoes itself.
    #[test]
    fn not_gives_the_opponent() {
        assert_eq!(!Color::White, Color::Black);
        assert_eq!(!Color::Black, Color::White);
        assert_eq!(!!Color::White, Color::White);
    }

    /// White moves up the board, Black down.
    #[test]
    fn forward_direction() {
        assert_eq!(Color::White.forward_rank_delta(), 1);
        assert_eq!(Color::Black.forward_rank_delta(), -1);
    }
}
