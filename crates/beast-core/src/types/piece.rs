//! Piece types and colored pieces. `PieceKind::value_hint` is a rough centipawn value for move
//! ordering and exchange estimates (pawn 100, knight and bishop 300, rook 500, queen 900, king 0);
//! `Piece` is one of 12 variants numbered `color * 6 + kind`. [`PieceKind::letter`] and
//! [`PieceKind::from_letter`] read the one table of piece letters that FEN, UCI and SAN share.

use super::Color;

/// The lowercase letter of each kind, indexed by its discriminant: the only table of piece letters.
const LETTERS: [char; 6] = ['p', 'n', 'b', 'r', 'q', 'k'];

/// A piece type without color, from pawn to king.
///
/// The discriminants are fixed (`Pawn = 0` … `King = 5`), so `kind as usize` indexes per-kind
/// arrays.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PieceKind {
    /// Pawn.
    Pawn = 0,
    /// Knight.
    Knight = 1,
    /// Bishop.
    Bishop = 2,
    /// Rook.
    Rook = 3,
    /// Queen.
    Queen = 4,
    /// King.
    King = 5,
}

impl PieceKind {
    /// Every kind, indexed by its discriminant.
    pub(crate) const ALL: [Self; 6] = [
        Self::Pawn,
        Self::Knight,
        Self::Bishop,
        Self::Rook,
        Self::Queen,
        Self::King,
    ];

    /// A rough material value in centipawns, for move ordering and exchange estimates.
    ///
    /// | Kind | Value |
    /// | --- | --- |
    /// | pawn | 100 |
    /// | knight, bishop | 300 |
    /// | rook | 500 |
    /// | queen | 900 |
    /// | king | 0 |
    ///
    /// The king cannot be exchanged, so it has no value. Evaluation uses its own weights, not these
    /// numbers.
    #[must_use]
    pub const fn value_hint(self) -> i32 {
        match self {
            Self::Pawn => 100,
            Self::Knight | Self::Bishop => 300,
            Self::Rook => 500,
            Self::Queen => 900,
            Self::King => 0,
        }
    }

    /// The lowercase letter of the kind: `p`, `n`, `b`, `r`, `q` or `k`. UCI writes promotions with
    /// it; FEN writes it in upper case for White, and SAN in upper case for every piece but the
    /// pawn.
    #[must_use]
    pub const fn letter(self) -> char {
        LETTERS[self as usize]
    }

    /// The kind whose lowercase letter is `letter`; `None` for any other character, an upper-case
    /// letter included. The inverse of [`PieceKind::letter`].
    #[must_use]
    pub const fn from_letter(letter: char) -> Option<Self> {
        let mut index = 0;
        while index < LETTERS.len() {
            if LETTERS[index] == letter {
                return Some(Self::ALL[index]);
            }
            index += 1;
        }
        None
    }

    /// Whether the piece attacks along lines that other pieces can block: bishop, rook and queen.
    #[must_use]
    pub const fn is_slider(self) -> bool {
        matches!(self, Self::Bishop | Self::Rook | Self::Queen)
    }
}

/// A piece of a given color: one of 12 variants, built with [`Piece::new`] and taken apart with
/// [`Piece::color`] and [`Piece::kind`].
///
/// The discriminant is `color * 6 + kind`: white pieces are `0..6`, black pieces `6..12`, so
/// `piece as usize` indexes per-piece arrays.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Piece {
    /// White pawn.
    WhitePawn = 0,
    /// White knight.
    WhiteKnight = 1,
    /// White bishop.
    WhiteBishop = 2,
    /// White rook.
    WhiteRook = 3,
    /// White queen.
    WhiteQueen = 4,
    /// White king.
    WhiteKing = 5,
    /// Black pawn.
    BlackPawn = 6,
    /// Black knight.
    BlackKnight = 7,
    /// Black bishop.
    BlackBishop = 8,
    /// Black rook.
    BlackRook = 9,
    /// Black queen.
    BlackQueen = 10,
    /// Black king.
    BlackKing = 11,
}

impl Piece {
    /// The piece of `kind` that belongs to `color`.
    #[must_use]
    pub const fn new(color: Color, kind: PieceKind) -> Self {
        match (color, kind) {
            (Color::White, PieceKind::Pawn) => Self::WhitePawn,
            (Color::White, PieceKind::Knight) => Self::WhiteKnight,
            (Color::White, PieceKind::Bishop) => Self::WhiteBishop,
            (Color::White, PieceKind::Rook) => Self::WhiteRook,
            (Color::White, PieceKind::Queen) => Self::WhiteQueen,
            (Color::White, PieceKind::King) => Self::WhiteKing,
            (Color::Black, PieceKind::Pawn) => Self::BlackPawn,
            (Color::Black, PieceKind::Knight) => Self::BlackKnight,
            (Color::Black, PieceKind::Bishop) => Self::BlackBishop,
            (Color::Black, PieceKind::Rook) => Self::BlackRook,
            (Color::Black, PieceKind::Queen) => Self::BlackQueen,
            (Color::Black, PieceKind::King) => Self::BlackKing,
        }
    }

    /// The side the piece belongs to: White for discriminants `0..6`, Black for `6..12`.
    #[must_use]
    pub const fn color(self) -> Color {
        if (self as u8) < 6 {
            Color::White
        } else {
            Color::Black
        }
    }

    /// The piece type without color: the discriminant modulo 6.
    #[must_use]
    pub const fn kind(self) -> PieceKind {
        PieceKind::ALL[(self as u8 % 6) as usize]
    }
}

#[cfg(test)]
mod tests {
    //! Pieces built from a color and a kind, and the per-kind properties.

    use super::*;

    /// Both colors.
    const COLORS: [Color; 2] = [Color::White, Color::Black];

    /// Each kind has the letter of the chess notations, and the letter reads back as the kind.
    #[test]
    fn letters() {
        let letters: String = PieceKind::ALL.iter().map(|kind| kind.letter()).collect();
        assert_eq!(letters, "pnbrqk");
        for kind in PieceKind::ALL {
            assert_eq!(PieceKind::from_letter(kind.letter()), Some(kind));
        }
        for other in ['P', 'K', 'x', '1', ' ', 'é'] {
            assert_eq!(PieceKind::from_letter(other), None, "{other:?}");
        }
    }

    /// A piece gives back its color and kind, and its discriminant is `color * 6 + kind`.
    #[test]
    fn pieces_round_trip() {
        for color in COLORS {
            for kind in PieceKind::ALL {
                let piece = Piece::new(color, kind);
                assert_eq!((piece.color(), piece.kind()), (color, kind));
                assert_eq!(piece as u8, color as u8 * 6 + kind as u8);
            }
        }
    }

    /// Bishops, rooks and queens slide; values grow from pawn to queen.
    #[test]
    fn kind_properties() {
        let sliders: Vec<PieceKind> = PieceKind::ALL
            .into_iter()
            .filter(|kind| kind.is_slider())
            .collect();
        assert_eq!(
            sliders,
            [PieceKind::Bishop, PieceKind::Rook, PieceKind::Queen]
        );
        assert!(PieceKind::Pawn.value_hint() < PieceKind::Knight.value_hint());
        assert_eq!(
            PieceKind::Knight.value_hint(),
            PieceKind::Bishop.value_hint()
        );
        assert!(PieceKind::Rook.value_hint() < PieceKind::Queen.value_hint());
        assert_eq!(PieceKind::King.value_hint(), 0);
    }
}
