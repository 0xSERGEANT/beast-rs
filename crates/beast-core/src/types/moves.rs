//! Moves packed into 16 bits: origin (bits 0–5), destination (6–11), `MoveKind` (12–13) and
//! promotion piece (14–15: knight, bishop, rook, queen). Every `u16` decodes to a valid move, and
//! castling is encoded as the king's move (e1g1). `MoveList` holds up to 256 moves in a fixed array
//! without heap allocation; a legal position has at most 218. Encoding, decoding and the list
//! operations are `const`.

use std::fmt::{self, Write as _};
use std::iter::Copied;
use std::slice;

use super::{PieceKind, Square};

/// What a move does besides moving a piece from one square to another.
///
/// The discriminant is the 2-bit code stored in [`Move`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum MoveKind {
    /// A quiet move or an ordinary capture.
    Normal = 0,
    /// A pawn capture en passant: the captured pawn is not on the destination square.
    EnPassant = 1,
    /// Castling, encoded as the king's move; the rook moves too.
    Castling = 2,
    /// A pawn reaching the last rank and turning into [`Move::promotion`].
    Promotion = 3,
}

impl MoveKind {
    /// Every kind, indexed by its 2-bit code.
    const ALL: [Self; 4] = [
        Self::Normal,
        Self::EnPassant,
        Self::Castling,
        Self::Promotion,
    ];
}

/// Promotion pieces, indexed by their 2-bit code in [`Move`].
const PROMOTIONS: [PieceKind; 4] = [
    PieceKind::Knight,
    PieceKind::Bishop,
    PieceKind::Rook,
    PieceKind::Queen,
];

/// UCI letters of the promotion pieces, indexed by the same 2-bit code.
const PROMOTION_LETTERS: [char; 4] = ['n', 'b', 'r', 'q'];

/// A move with its flags, packed into 16 bits.
///
/// | Bits | Field |
/// | --- | --- |
/// | 0–5 | origin square |
/// | 6–11 | destination square |
/// | 12–13 | [`MoveKind`] |
/// | 14–15 | promotion piece: knight, bishop, rook, queen |
///
/// Every bit pattern decodes to a valid move, so no `Move` value is malformed. Whether a move is
/// legal depends on the position, not on this type.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Move(u16);

impl Move {
    /// A quiet move or an ordinary capture from `from` to `to`.
    #[must_use]
    pub const fn new(from: Square, to: Square) -> Self {
        Self::pack(from, to, MoveKind::Normal, 0)
    }

    /// A pawn capture en passant from `from` to the empty square `to`.
    #[must_use]
    pub const fn new_en_passant(from: Square, to: Square) -> Self {
        Self::pack(from, to, MoveKind::EnPassant, 0)
    }

    /// Castling, encoded as the king's move: e1g1, e1c1, e8g8 or e8c8.
    #[must_use]
    pub const fn new_castling(king_from: Square, king_to: Square) -> Self {
        Self::pack(king_from, king_to, MoveKind::Castling, 0)
    }

    /// A pawn move from `from` to `to` that promotes to `piece`; `None` unless `piece` is a knight,
    /// bishop, rook or queen.
    #[must_use]
    pub const fn new_promotion(from: Square, to: Square, piece: PieceKind) -> Option<Self> {
        let code = match piece {
            PieceKind::Knight => 0,
            PieceKind::Bishop => 1,
            PieceKind::Rook => 2,
            PieceKind::Queen => 3,
            PieceKind::Pawn | PieceKind::King => return None,
        };
        Some(Self::pack(from, to, MoveKind::Promotion, code))
    }

    /// Packs the fields into the layout described on [`Move`].
    const fn pack(from: Square, to: Square, kind: MoveKind, promotion: u16) -> Self {
        Self(from.index() as u16 | (to.index() as u16) << 6 | (kind as u16) << 12 | promotion << 14)
    }

    /// The square the piece leaves.
    #[must_use]
    pub const fn from(self) -> Square {
        Square::from_low_bits(self.field(0))
    }

    /// The square the piece arrives at.
    #[must_use]
    pub const fn to(self) -> Square {
        Square::from_low_bits(self.field(6))
    }

    /// What the move does besides moving the piece.
    #[must_use]
    pub const fn kind(self) -> MoveKind {
        MoveKind::ALL[(self.field(12) & 0b11) as usize]
    }

    /// The piece a pawn promotes to; `None` unless the move is a [`MoveKind::Promotion`].
    #[must_use]
    pub const fn promotion(self) -> Option<PieceKind> {
        match self.kind() {
            MoveKind::Promotion => Some(PROMOTIONS[self.promotion_code()]),
            MoveKind::Normal | MoveKind::EnPassant | MoveKind::Castling => None,
        }
    }

    /// The 2-bit promotion code, `0..4`; meaningful only for [`MoveKind::Promotion`].
    const fn promotion_code(self) -> usize {
        (self.field(14) & 0b11) as usize
    }

    /// The move in the long algebraic notation used by UCI: `e2e4`, `e1g1`, `e7e8q`. The same text
    /// as [`Display`](fmt::Display).
    #[must_use]
    pub fn to_uci(self) -> String {
        self.to_string()
    }

    /// The low eight bits of the move shifted right by `shift`; callers mask out their field.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "keeping only the low byte is the point; callers mask it further"
    )]
    const fn field(self, shift: u32) -> u8 {
        (self.0 >> shift) as u8
    }
}

/// The UCI notation of the move, as returned by [`Move::to_uci`].
impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.from(), self.to())?;
        if self.kind() == MoveKind::Promotion {
            f.write_char(PROMOTION_LETTERS[self.promotion_code()])?;
        }
        Ok(())
    }
}

/// A list of up to [`MoveList::CAPACITY`] moves in a fixed array, without heap allocation.
///
/// The move generator fills it once per node, so it lives on the stack. `for mv in &list` walks
/// the moves in push order.
#[derive(Clone)]
pub struct MoveList {
    /// Storage; only the first `len` entries are moves of the list.
    moves: [Move; Self::CAPACITY],
    /// The number of moves in the list.
    len: usize,
}

impl MoveList {
    /// The maximum number of moves; a legal chess position has at most 218.
    pub const CAPACITY: usize = 256;

    /// An empty list.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            moves: [Move(0); Self::CAPACITY],
            len: 0,
        }
    }

    /// Appends `mv` to the end of the list.
    ///
    /// # Panics
    ///
    /// If the list already holds [`MoveList::CAPACITY`] moves, which no legal position reaches.
    pub const fn push(&mut self, mv: Move) {
        self.moves[self.len] = mv;
        self.len += 1;
    }

    /// The moves in the order they were pushed.
    pub fn iter(&self) -> impl Iterator<Item = Move> {
        self.into_iter()
    }

    /// The number of moves in the list.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Whether the list holds no moves.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The moves of the list as a slice.
    const fn as_slice(&self) -> &[Move] {
        self.moves.split_at(self.len).0
    }
}

/// An empty list, the same as [`MoveList::new`].
impl Default for MoveList {
    fn default() -> Self {
        Self::new()
    }
}

/// The moves in push order, by value: `for mv in &list`.
impl<'a> IntoIterator for &'a MoveList {
    type Item = Move;
    type IntoIter = Copied<slice::Iter<'a, Move>>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter().copied()
    }
}

/// The moves of the list only, not the unused storage.
impl fmt::Debug for MoveList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self).finish()
    }
}
