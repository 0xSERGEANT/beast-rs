//! `BoardState`: where the pieces stand, kept twice. Bitboards by kind (`by_kind[6]`) and by color
//! (`by_color[2]`) answer set questions fast; the mailbox (`[Option<Piece>; 64]`) answers "what
//! stands on this square". Every change updates both, and `is_consistent` checks that they agree.

use crate::bitboard::Bitboard;
use crate::types::{Color, Piece, PieceKind, Square};

/// The placement of the pieces as bitboards and as a mailbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BoardState {
    /// The squares of each piece kind, both colors together, indexed by `PieceKind as usize`.
    by_kind: [Bitboard; 6],
    /// The squares of each side, indexed by `Color as usize`.
    by_color: [Bitboard; 2],
    /// The piece on each square, indexed by `Square::index`.
    mailbox: [Option<Piece>; 64],
}

impl BoardState {
    /// A board without pieces.
    pub(crate) const fn empty() -> Self {
        Self {
            by_kind: [Bitboard::EMPTY; 6],
            by_color: [Bitboard::EMPTY; 2],
            mailbox: [None; 64],
        }
    }

    /// Puts `piece` on the empty square `sq`.
    ///
    /// In debug builds, putting a piece on an occupied square panics.
    pub(crate) fn put(&mut self, sq: Square, piece: Piece) {
        debug_assert!(self.piece_on(sq).is_none(), "{sq} is occupied");
        self.toggle(sq, piece);
        self.mailbox[usize::from(sq.index())] = Some(piece);
    }

    /// Takes the piece off `sq` and returns it; `None` and no change when the square is empty.
    pub(crate) fn remove(&mut self, sq: Square) -> Option<Piece> {
        let piece = self.mailbox[usize::from(sq.index())].take()?;
        self.toggle(sq, piece);
        Some(piece)
    }

    /// Flips the bit of `sq` in the bitboards of `piece`'s kind and color.
    fn toggle(&mut self, sq: Square, piece: Piece) {
        let bit = Bitboard::from_square(sq);
        self.by_kind[piece.kind() as usize] ^= bit;
        self.by_color[piece.color() as usize] ^= bit;
    }

    /// The piece on `sq`, if any.
    pub(crate) const fn piece_on(&self, sq: Square) -> Option<Piece> {
        self.mailbox[sq.index() as usize]
    }

    /// The squares of the pieces of `kind` that belong to `color`.
    pub(crate) fn pieces(&self, color: Color, kind: PieceKind) -> Bitboard {
        self.by_kind[kind as usize] & self.by_color[color as usize]
    }

    /// The squares of the pieces of `kind` of both colors.
    pub(crate) const fn of_kind(&self, kind: PieceKind) -> Bitboard {
        self.by_kind[kind as usize]
    }

    /// The squares of every piece of `color`.
    pub(crate) const fn occupied_by(&self, color: Color) -> Bitboard {
        self.by_color[color as usize]
    }

    /// The squares of every piece on the board.
    pub(crate) fn occupied(&self) -> Bitboard {
        self.by_color[Color::White as usize] | self.by_color[Color::Black as usize]
    }

    /// Whether the bitboards and the mailbox describe the same placement: kinds do not overlap,
    /// colors do not overlap, both cover the same squares, and each square's bits match the piece
    /// in the mailbox.
    pub(crate) fn is_consistent(&self) -> bool {
        let kinds = self
            .by_kind
            .iter()
            .fold(Bitboard::EMPTY, |all, &set| all | set);
        let kinds_disjoint =
            self.by_kind.iter().map(|set| set.count()).sum::<u32>() == kinds.count();
        let colors_disjoint = (self.by_color[0] & self.by_color[1]).is_empty();
        kinds_disjoint
            && colors_disjoint
            && kinds == self.occupied()
            && (0..64).filter_map(Square::from_index).all(|sq| {
                self.piece_on(sq).map_or(!kinds.contains(sq), |piece| {
                    self.pieces(piece.color(), piece.kind()).contains(sq)
                })
            })
    }
}

#[cfg(test)]
impl BoardState {
    /// Writes `piece` into the mailbox at `sq` and leaves the bitboards as they are: a board whose
    /// two representations disagree, for the tests of the invariant check.
    pub(crate) fn overwrite_mailbox(&mut self, sq: Square, piece: Option<Piece>) {
        self.mailbox[usize::from(sq.index())] = piece;
    }
}

#[cfg(test)]
mod tests {
    //! Putting and removing pieces keeps the bitboards and the mailbox in agreement.

    use super::*;
    use crate::testing::at;
    use crate::types::{File, Rank};

    /// An empty board is consistent and has no pieces.
    #[test]
    fn empty_board() {
        let board = BoardState::empty();
        assert!(board.is_consistent());
        assert!(board.occupied().is_empty());
        assert_eq!(board.piece_on(at(File::E, Rank::R1)), None);
    }

    /// Pieces appear in the mailbox and in the bitboards of their kind and color.
    #[test]
    fn put_updates_both_representations() {
        let mut board = BoardState::empty();
        let e1 = at(File::E, Rank::R1);
        let e8 = at(File::E, Rank::R8);
        let d2 = at(File::D, Rank::R2);
        board.put(e1, Piece::WhiteKing);
        board.put(e8, Piece::BlackKing);
        board.put(d2, Piece::WhitePawn);
        assert!(board.is_consistent());
        assert_eq!(board.piece_on(d2), Some(Piece::WhitePawn));
        assert_eq!(
            board.pieces(Color::White, PieceKind::King),
            Bitboard::from_square(e1)
        );
        assert_eq!(board.pieces(Color::Black, PieceKind::Pawn), Bitboard::EMPTY);
        assert_eq!(board.occupied_by(Color::White).count(), 2);
        assert_eq!(board.occupied().count(), 3);
    }

    /// Removing returns the piece, clears both representations, and does nothing on an empty square.
    #[test]
    fn remove_restores_the_board() {
        let mut board = BoardState::empty();
        let before = board.clone();
        let c3 = at(File::C, Rank::R3);
        board.put(c3, Piece::BlackKnight);
        assert_eq!(board.remove(c3), Some(Piece::BlackKnight));
        assert_eq!(board.remove(c3), None);
        assert_eq!(board, before);
        assert!(board.is_consistent());
    }

    /// A placement with a mailbox entry but no matching bit is detected as inconsistent.
    #[test]
    fn detects_disagreement() {
        let mut board = BoardState::empty();
        board.mailbox[0] = Some(Piece::WhiteRook);
        assert!(!board.is_consistent());
        let mut board = BoardState::empty();
        board.by_kind[PieceKind::Queen as usize] = Bitboard::from_square(at(File::D, Rank::R1));
        assert!(!board.is_consistent());
    }

    /// Putting a piece on an occupied square is a bug caught in debug builds.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "is occupied")]
    fn put_on_occupied_square_panics_in_debug() {
        let mut board = BoardState::empty();
        let a1 = at(File::A, Rank::R1);
        board.put(a1, Piece::WhiteRook);
        board.put(a1, Piece::BlackRook);
    }
}
