//! The rules of a valid position (ADR 0018), in one function that [`Position::from_fen`] and the
//! invariant check after every change both call, so the two cannot disagree about a position. The
//! rules follow from the moves of the FIDE Laws of Chess in force from 1 January 2023, the edition
//! of ADR 0027: one king per side, pawns that never stand on their first rank and promote on the
//! last, at most eight promotions per side, and castling and en passant as Article 3 defines them.

use super::{FenError, Position};
use crate::bitboard::Bitboard;
use crate::board_state::BoardState;
use crate::types::{CastlingPath, Color, Piece, PieceKind, Rank, Square};

/// The pawns a side starts with; every extra piece takes the place of one of them.
const PAWNS_PER_SIDE: u32 = 8;

impl Position {
    /// The first rule of a valid position that this position breaks, in the order of ADR 0018:
    /// one king per side, no pawn on the first or eighth rank, the material limit, the side not to
    /// move not in check, castling rights with their king and rook in place, and an en passant
    /// square behind a pawn that has just made a double step.
    ///
    /// Only the placement, the side to move, the castling rights and the en passant square are
    /// read, so the rules can be checked before the key and the checkers are computed. Whether a
    /// capture on the en passant square is legal is not a rule: such a square is dropped, not
    /// rejected (ADR 0015).
    pub(super) fn check_rules(&self) -> Result<(), FenError> {
        let board = &self.board;
        for color in [Color::White, Color::Black] {
            if board.pieces(color, PieceKind::King).count() != 1 {
                return Err(FenError::Kings);
            }
        }
        let back_ranks = Bitboard::rank(Rank::R1) | Bitboard::rank(Rank::R8);
        if !(board.of_kind(PieceKind::Pawn) & back_ranks).is_empty() {
            return Err(FenError::PawnOnBackRank);
        }
        for color in [Color::White, Color::Black] {
            if !has_possible_material(board, color) {
                return Err(FenError::Material);
            }
        }
        let them = !self.side;
        if !(self.attackers(self.king(them), board.occupied()) & board.occupied_by(self.side))
            .is_empty()
        {
            return Err(FenError::OpponentInCheck);
        }
        for path in CastlingPath::ALL {
            let (color, side) = (path.color, path.side);
            if self.state.castling.has(color, side)
                && (board.piece_on(path.king_from) != Some(Piece::new(color, PieceKind::King))
                    || board.piece_on(path.rook_from) != Some(Piece::new(color, PieceKind::Rook)))
            {
                return Err(FenError::Castling);
            }
        }
        if let Some(target) = self.state.en_passant
            && !self.follows_a_double_step(target)
        {
            return Err(FenError::EnPassant);
        }
        Ok(())
    }

    /// Whether `target` is the empty square a pawn of the side not to move has just passed with a
    /// double step: the pawn stands in front of it, and its origin square is empty.
    fn follows_a_double_step(&self, target: Square) -> bool {
        // The ranks of the square, the pawn and its origin, seen from the side to move.
        let (target_rank, pawn_rank, origin_rank) = match self.side {
            Color::White => (Rank::R6, Rank::R5, Rank::R7),
            Color::Black => (Rank::R3, Rank::R4, Rank::R2),
        };
        let file = target.file();
        target.rank() == target_rank
            && self.board.piece_on(Square::from_coords(file, pawn_rank))
                == Some(Piece::new(!self.side, PieceKind::Pawn))
            && self.board.piece_on(target).is_none()
            && self
                .board
                .piece_on(Square::from_coords(file, origin_rank))
                .is_none()
    }
}

/// Whether `color` has no more material than its eight pawns can account for: pawns plus extra
/// pieces are at most eight. Extra pieces are queens beyond one, rooks and knights beyond two, and
/// bishops beyond one on each square color, since each of them needs a promotion.
fn has_possible_material(board: &BoardState, color: Color) -> bool {
    let count = |kind| board.pieces(color, kind).count();
    let bishops = board.pieces(color, PieceKind::Bishop);
    let dark_bishops = (bishops & Bitboard::DARK_SQUARES).count();
    let light_bishops = bishops.count() - dark_bishops;
    let extra = count(PieceKind::Queen).saturating_sub(1)
        + count(PieceKind::Rook).saturating_sub(2)
        + count(PieceKind::Knight).saturating_sub(2)
        + dark_bishops.saturating_sub(1)
        + light_bishops.saturating_sub(1);
    count(PieceKind::Pawn) + extra <= PAWNS_PER_SIDE
}

#[cfg(test)]
mod tests {
    //! One test per rule, the order of the rules, the known answers for the heaviest positions and
    //! a property test that no valid position overflows a `MoveList`.

    use proptest::prelude::*;

    use super::*;
    use crate::position::{All, piece_attacks};
    use crate::types::{CastlingRights, File, MoveList};

    /// The error `from_fen` gives for `fen`, which must break a rule.
    fn broken_rule(fen: &str) -> FenError {
        match Position::from_fen(fen) {
            Ok(position) => panic!("{fen} was accepted as {position:?}"),
            Err(error) => error,
        }
    }

    /// A side without a king, or with two, breaks the first rule.
    #[test]
    fn each_side_has_one_king() {
        assert_eq!(broken_rule("8/8/8/8/8/8/8/4K3 w - - 0 1"), FenError::Kings);
        assert_eq!(
            broken_rule("4k3/8/8/8/8/8/8/3KK3 w - - 0 1"),
            FenError::Kings
        );
    }

    /// A pawn on the first or the eighth rank breaks the second rule.
    #[test]
    fn no_pawn_on_a_back_rank() {
        assert_eq!(
            broken_rule("4k2P/8/8/8/8/8/8/4K3 w - - 0 1"),
            FenError::PawnOnBackRank
        );
        assert_eq!(
            broken_rule("4k3/8/8/8/8/8/8/4K2p w - - 0 1"),
            FenError::PawnOnBackRank
        );
    }

    /// 25 queens are more than eight promotions can give: the position that overflowed a
    /// `MoveList` before the material rule existed.
    #[test]
    fn rejects_more_material_than_a_game_can_have() {
        assert_eq!(
            broken_rule("QQQQ1Qnk/Q3Q1pp/Q5QQ/Q6Q/Q6Q/Q6Q/QQ5Q/K1QQQQQQ w - - 0 1"),
            FenError::Material
        );
    }

    /// Bishops count per square color: two light-squared bishops need a promotion, so they do
    /// not fit next to eight pawns, but fit next to seven.
    #[test]
    fn bishops_count_per_square_color() {
        // b1 and d1 are both light squares.
        assert_eq!(
            broken_rule("4k3/8/8/8/8/8/PPPPPPPP/1B1BK3 w - - 0 1"),
            FenError::Material
        );
        assert!(Position::from_fen("4k3/8/8/8/8/8/PPPPPPP1/1B1BK3 w - - 0 1").is_ok());
        // b1 is light and c1 dark: the two bishops a side starts with.
        assert!(Position::from_fen("4k3/8/8/8/8/8/PPPPPPPP/1BB1K3 w - - 0 1").is_ok());
    }

    /// The material rule applies to Black as to White.
    #[test]
    fn material_rule_applies_to_black() {
        assert_eq!(
            broken_rule("nnnk4/pppppppp/8/8/8/8/8/4K3 w - - 0 1"),
            FenError::Material
        );
    }

    /// The side that is not to move must not be in check.
    #[test]
    fn side_not_to_move_is_not_in_check() {
        assert_eq!(
            broken_rule("4k3/8/8/8/8/8/8/4R1K1 w - - 0 1"),
            FenError::OpponentInCheck
        );
    }

    /// A castling right needs its king and rook on their starting squares.
    #[test]
    fn castling_right_needs_king_and_rook() {
        assert_eq!(
            broken_rule("4k3/8/8/8/8/8/8/4K3 w K - 0 1"),
            FenError::Castling
        );
        // The rook of the queen side stands on b8 instead of a8.
        assert_eq!(
            broken_rule("1r2k3/8/8/8/8/8/8/4K3 w q - 0 1"),
            FenError::Castling
        );
    }

    /// An en passant square needs a pawn that has just passed it with a double step.
    #[test]
    fn en_passant_square_follows_a_double_step() {
        assert_eq!(
            broken_rule("4k3/8/8/8/8/8/8/4K3 w - e6 0 1"),
            FenError::EnPassant
        );
        // The square of the wrong side: White is to move, so the square must be on rank 6.
        assert_eq!(
            broken_rule("4k3/8/8/8/4P3/8/8/4K3 w - e3 0 1"),
            FenError::EnPassant
        );
    }

    /// When a position breaks several rules, the error names the first in the order of ADR 0018.
    #[test]
    fn the_first_broken_rule_is_reported() {
        // No black king and a pawn on the eighth rank.
        assert_eq!(broken_rule("7P/8/8/8/8/8/8/4K3 w - - 0 1"), FenError::Kings);
        // Ten white queens and the black king in check.
        assert_eq!(
            broken_rule("4k3/8/8/8/8/QQQQQ3/QQQQQ3/4K3 w - - 0 1"),
            FenError::Material
        );
    }

    /// The position with the most legal moves known, 218, has the most material the rules allow
    /// and is accepted.
    #[test]
    fn position_with_218_moves_is_valid() {
        let fen = "R6R/3Q4/1Q4Q1/4Q3/2Q4Q/Q4Q2/pp1Q4/kBNN1KB1 w - - 0 1";
        let position = Position::from_fen(fen).unwrap_or_else(|err| panic!("{fen}: {err}"));
        let mut moves = MoveList::new();
        position.generate::<All>(&mut moves);
        assert_eq!(moves.len(), 218);
    }

    /// The invariant check fails on a position that breaks a rule, here a castling right whose
    /// rook has been taken off the board.
    #[test]
    fn invariant_check_detects_a_broken_rule() {
        let mut position = Position::startpos();
        let h1 = Square::from_coords(File::H, Rank::R1);
        assert!(position.board.remove(h1).is_some());
        assert_eq!(position.check_rules(), Err(FenError::Castling));
        assert_eq!(
            position.broken_invariant(),
            Some(super::super::Invariant::Rules(FenError::Castling))
        );
    }

    /// The pieces White can have at most: the starting set without its pawns, plus `pawns` pawns
    /// and `8 - pawns` extra pieces chosen by `extras` (0 queen, 1 rook, 2 knight, 3 light-squared
    /// bishop, 4 dark-squared bishop). A bishop is paired with whether it must stand on a dark
    /// square.
    fn heaviest_white_set(pawns: usize, extras: &[u8]) -> Vec<(PieceKind, Option<bool>)> {
        let mut set = vec![
            (PieceKind::King, None),
            (PieceKind::Queen, None),
            (PieceKind::Rook, None),
            (PieceKind::Rook, None),
            (PieceKind::Knight, None),
            (PieceKind::Knight, None),
            (PieceKind::Bishop, Some(false)),
            (PieceKind::Bishop, Some(true)),
        ];
        set.extend(std::iter::repeat_n((PieceKind::Pawn, None), pawns));
        set.extend(extras.iter().take(8 - pawns).map(|extra| match extra {
            0 => (PieceKind::Queen, None),
            1 => (PieceKind::Rook, None),
            2 => (PieceKind::Knight, None),
            3 => (PieceKind::Bishop, Some(false)),
            _ => (PieceKind::Bishop, Some(true)),
        }));
        set
    }

    proptest! {
        #![proptest_config(crate::types::proptest::config())]

        /// Positions with the heaviest material the rules allow for the side to move, against a
        /// lone king, are valid and never have more legal moves than a `MoveList` holds: the
        /// generator would panic on the move past its capacity. Each white piece goes on the first
        /// free square of a shuffled order where it may stand and does not attack the black king;
        /// later pieces can only block lines, so the black king stays out of check.
        #[test]
        fn heaviest_material_fits_a_move_list(
            pawns in 0usize..=8,
            extras in proptest::collection::vec(0u8..5, 8),
            order in Just((0u8..64).collect::<Vec<_>>()).prop_shuffle(),
            black_king in 0u8..64,
        ) {
            let mut board = BoardState::empty();
            let black_king = Square::from_low_bits(black_king);
            board.put(black_king, Piece::new(Color::Black, PieceKind::King));
            for (kind, dark) in heaviest_white_set(pawns, &extras) {
                let piece = Piece::new(Color::White, kind);
                let fits = |sq: Square, board: &BoardState| {
                    let occupied = board.occupied() | Bitboard::from_square(sq);
                    board.piece_on(sq).is_none()
                        && (kind != PieceKind::Pawn || !matches!(sq.rank(), Rank::R1 | Rank::R8))
                        && dark.is_none_or(|dark| Bitboard::DARK_SQUARES.contains(sq) == dark)
                        && !piece_attacks(piece, sq, occupied).contains(black_king)
                };
                let square = order
                    .iter()
                    .map(|&index| Square::from_low_bits(index))
                    .find(|&sq| fits(sq, &board));
                if let Some(sq) = square {
                    board.put(sq, piece);
                }
            }
            prop_assume!(board.pieces(Color::White, PieceKind::King).count() == 1);
            let position =
                Position::assemble(board, Color::White, CastlingRights::NONE, None, 0, 1);
            prop_assert_eq!(position.check_rules(), Ok(()), "{}", position.to_fen());
            let position = position.completed();
            let mut moves = MoveList::new();
            position.generate::<All>(&mut moves);
            prop_assert_eq!(position.broken_invariant(), None, "{:?}", position);
        }
    }
}
