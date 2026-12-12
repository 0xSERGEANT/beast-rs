//! Moves packed into 16 bits: origin (bits 0–5), destination (6–11), `MoveKind` (12–13) and
//! promotion piece (14–15: knight, bishop, rook, queen). Every `u16` decodes to a valid move,
//! equality compares the 16 bits, and every constructor writes 0 into the bits its kind does not
//! use (ADR 0025). Castling is encoded as the king's move (e1g1). `MoveList` holds up to 256 moves in a fixed array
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

/// Promotion pieces, indexed by their 2-bit code in [`Move`]: the only list of them, which both
/// the encoder and the decoder read.
const PROMOTIONS: [PieceKind; 4] = [
    PieceKind::Knight,
    PieceKind::Bishop,
    PieceKind::Rook,
    PieceKind::Queen,
];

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
///
/// Equality and hashing compare the 16 bits (ADR 0025). The constructors write 0 into the bits
/// that their kind does not use, so every move they build has one encoding. A value made with
/// [`Move::from_bits`] can have stray promotion bits on a move of another kind: it decodes to the
/// same fields as the constructed move but is not equal to it, and no position holds it as a legal
/// move.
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
        // The code is the position of `piece` in `PROMOTIONS`, counted in a `u16` so that it needs
        // no cast into the move.
        let mut code: u16 = 0;
        while (code as usize) < PROMOTIONS.len() {
            if PROMOTIONS[code as usize] as u8 == piece as u8 {
                return Some(Self::pack(from, to, MoveKind::Promotion, code));
            }
            code += 1;
        }
        None
    }

    /// The move with exactly these 16 bits, in the layout described on [`Move`]; the inverse of
    /// [`Move::bits`], for storing a move as a `u16` and reading it back.
    #[must_use]
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits)
    }

    /// The 16 bits of the move, in the layout described on [`Move`].
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Packs the fields into the layout described on [`Move`]; the promotion code is 0 unless the
    /// kind is a promotion.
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
        if let Some(piece) = self.promotion() {
            f.write_char(piece.letter())?;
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
    /// If the list already holds [`MoveList::CAPACITY`] moves, which no valid position reaches
    /// (ADR 0018).
    pub const fn push(&mut self, mv: Move) {
        assert!(
            self.len < Self::CAPACITY,
            "MoveList is full: a valid position never has more than 256 moves"
        );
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

#[cfg(test)]
mod tests {
    //! Lossless `Move` encoding for every combination of fields, and the move list.

    use std::collections::HashSet;

    use super::*;
    use crate::types::{File, Rank};

    /// Every square of the board, a1 to h8.
    fn squares() -> impl Iterator<Item = Square> {
        (0..64).filter_map(Square::from_index)
    }

    /// The square on `file` and `rank`.
    fn sq(file: File, rank: Rank) -> Square {
        Square::from_coords(file, rank)
    }

    /// Every move that can be built: all pairs of squares, every kind, every promotion piece.
    fn every_move() -> Vec<(Move, Square, Square, MoveKind, Option<PieceKind>)> {
        let mut moves = Vec::new();
        for from in squares() {
            for to in squares() {
                moves.push((Move::new(from, to), from, to, MoveKind::Normal, None));
                moves.push((
                    Move::new_en_passant(from, to),
                    from,
                    to,
                    MoveKind::EnPassant,
                    None,
                ));
                moves.push((
                    Move::new_castling(from, to),
                    from,
                    to,
                    MoveKind::Castling,
                    None,
                ));
                for piece in PROMOTIONS {
                    let mv = Move::new_promotion(from, to, piece).unwrap();
                    moves.push((mv, from, to, MoveKind::Promotion, Some(piece)));
                }
            }
        }
        moves
    }

    /// Every constructor writes 0 into the promotion bits unless it builds a promotion (ADR 0025).
    #[test]
    fn constructors_leave_unused_bits_zero() {
        for (mv, .., kind, _) in every_move() {
            if kind != MoveKind::Promotion {
                assert_eq!(mv.bits() >> 14, 0, "{mv:?}");
            }
        }
    }

    /// The raw conversion keeps all 16 bits, in both directions.
    #[test]
    fn raw_bits_round_trip() {
        for bits in 0..=u16::MAX {
            assert_eq!(Move::from_bits(bits).bits(), bits);
        }
        let mv = Move::new(sq(File::E, Rank::R2), sq(File::E, Rank::R4));
        assert_eq!(Move::from_bits(mv.bits()), mv);
    }

    /// Stray promotion bits on a move of another kind decode to the same fields, but equality
    /// compares bits, so the two values differ.
    #[test]
    fn equality_compares_bits() {
        let plain = Move::from_bits(0);
        let stray = Move::from_bits(1 << 14);
        assert_eq!(
            (plain.from(), plain.to(), plain.kind(), plain.promotion()),
            (stray.from(), stray.to(), stray.kind(), stray.promotion())
        );
        assert_ne!(plain, stray);
    }

    /// Encoding and decoding give back the same origin, destination, kind and promotion piece.
    #[test]
    fn every_move_round_trips() {
        let moves = every_move();
        assert_eq!(moves.len(), 64 * 64 * 7);
        for (mv, from, to, kind, promotion) in moves {
            assert_eq!(
                (mv.from(), mv.to(), mv.kind(), mv.promotion()),
                (from, to, kind, promotion)
            );
        }
    }

    /// Different fields never share an encoding.
    #[test]
    fn distinct_moves_have_distinct_encodings() {
        let encodings: HashSet<Move> = every_move().into_iter().map(|(mv, ..)| mv).collect();
        assert_eq!(encodings.len(), 64 * 64 * 7);
    }

    /// Every `u16` decodes to a move whose promotion piece exists exactly for promotions.
    #[test]
    fn every_bit_pattern_decodes() {
        for bits in 0..=u16::MAX {
            let mv = Move(bits);
            assert!(mv.from().index() < 64 && mv.to().index() < 64);
            assert_eq!(mv.promotion().is_some(), mv.kind() == MoveKind::Promotion);
        }
    }

    /// Only knights, bishops, rooks and queens are promotion pieces.
    #[test]
    fn promotion_rejects_pawn_and_king() {
        let (from, to) = (sq(File::E, Rank::R7), sq(File::E, Rank::R8));
        assert_eq!(Move::new_promotion(from, to, PieceKind::Pawn), None);
        assert_eq!(Move::new_promotion(from, to, PieceKind::King), None);
    }

    /// UCI notation of a quiet move, castling, en passant and promotions; `Display` is the same.
    #[test]
    fn uci_notation() {
        let e2e4 = Move::new(sq(File::E, Rank::R2), sq(File::E, Rank::R4));
        let castling = Move::new_castling(sq(File::E, Rank::R1), sq(File::G, Rank::R1));
        let en_passant = Move::new_en_passant(sq(File::E, Rank::R5), sq(File::D, Rank::R6));
        let queen = Move::new_promotion(
            sq(File::E, Rank::R7),
            sq(File::E, Rank::R8),
            PieceKind::Queen,
        );
        let knight = Move::new_promotion(
            sq(File::A, Rank::R2),
            sq(File::B, Rank::R1),
            PieceKind::Knight,
        );
        assert_eq!(e2e4.to_uci(), "e2e4");
        assert_eq!(castling.to_uci(), "e1g1");
        assert_eq!(en_passant.to_uci(), "e5d6");
        assert_eq!(queen.unwrap().to_uci(), "e7e8q");
        assert_eq!(knight.unwrap().to_uci(), "a2b1n");
        assert_eq!(e2e4.to_string(), e2e4.to_uci());
    }

    /// The list keeps moves in push order and reports its length.
    #[test]
    fn move_list_keeps_push_order() {
        let mut list = MoveList::new();
        assert!(list.is_empty());
        let moves: Vec<Move> = squares()
            .skip(1)
            .take(3)
            .map(|to| Move::new(sq(File::A, Rank::R1), to))
            .collect();
        for &mv in &moves {
            list.push(mv);
        }
        assert_eq!(list.len(), 3);
        assert!(!list.is_empty());
        assert_eq!(list.iter().collect::<Vec<_>>(), moves);
        assert_eq!((&list).into_iter().collect::<Vec<_>>(), moves);
        assert_eq!(format!("{list:?}"), format!("{moves:?}"));
    }

    /// A list holds exactly [`MoveList::CAPACITY`] moves.
    #[test]
    fn move_list_fills_to_capacity() {
        let mut list = MoveList::default();
        for _ in 0..MoveList::CAPACITY {
            list.push(Move::new(sq(File::A, Rank::R1), sq(File::A, Rank::R2)));
        }
        assert_eq!(list.len(), MoveList::CAPACITY);
    }
}
