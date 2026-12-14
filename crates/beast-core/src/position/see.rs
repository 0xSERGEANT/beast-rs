//! Static exchange evaluation (ADR 0007, ADR 0022): [`Position::see_ge`] plays out the captures on
//! one square, each side recapturing with its least valuable attacker, and compares the material
//! result with a threshold. Sliders behind the capturing pieces join in as the pieces in front
//! leave (x-rays), which is why SEE lives next to the bitboards.

use super::Position;
use crate::attacks;
use crate::bitboard::Bitboard;
use crate::types::{Color, Move, MoveKind, PieceKind};

/// The capturing pieces from the least to the most valuable, the king last.
const ORDER: [PieceKind; 6] = [
    PieceKind::Pawn,
    PieceKind::Knight,
    PieceKind::Bishop,
    PieceKind::Rook,
    PieceKind::Queen,
    PieceKind::King,
];

impl Position {
    /// Whether the exchange that `mv` starts on its destination square wins at least
    /// `threshold` centipawns for the side to move, with the piece values of
    /// [`PieceKind::value_hint`].
    ///
    /// What it computes (ADR 0022):
    ///
    /// * After `mv`, the sides capture on the destination square in turn, each with its least
    ///   valuable attacker in the order pawn, knight, bishop, rook, queen, king, and of several
    ///   attackers of one kind the one on the lowest square (a1 first, h8 last). Either side may
    ///   stop when going on would lose material.
    /// * Sliders behind a capturing piece join in when the piece leaves (x-rays).
    /// * The king captures only when the other side has no attacker left.
    /// * Pins work per side: while any piece that pins a piece of a side to its king is on the
    ///   board, no pinned piece of that side takes part, whichever piece pins it. Pins are taken
    ///   from the position before `mv`; a pinner leaves the board when it is captured in the
    ///   exchange.
    /// * Castling, en passant and promotions are an exchange worth 0: the answer is
    ///   `threshold <= 0`.
    /// * For a move that captures nothing the first capture gains 0, so `see_ge(mv, 0)` tells
    ///   whether the piece can stand on its destination square without losing material.
    ///
    /// `mv` must be legal in this position; nothing is checked, and for any other move the answer
    /// is unspecified (ADR 0021). [`Position::is_legal`] accepts any move.
    #[must_use]
    pub fn see_ge(&self, mv: Move, threshold: i32) -> bool {
        if mv.kind() != MoveKind::Normal {
            return threshold <= 0;
        }
        let (from, to) = (mv.from(), mv.to());
        let value = |sq| {
            self.board
                .piece_on(sq)
                .map_or(0, |piece| piece.kind().value_hint())
        };
        // `swap` is what the side to move would get if the exchange stopped now, measured
        // against the threshold; its sign flips with every capture.
        let mut swap = value(to) - threshold;
        if swap < 0 {
            return false;
        }
        swap = value(from) - swap;
        if swap <= 0 {
            return true;
        }

        let board = &self.board;
        let diagonal = board.of_kind(PieceKind::Bishop) | board.of_kind(PieceKind::Queen);
        let straight = board.of_kind(PieceKind::Rook) | board.of_kind(PieceKind::Queen);
        // For each color, the pieces pinned to its king and the enemy pieces pinning them.
        let pins = [
            self.blockers_and_pinners(Color::White),
            self.blockers_and_pinners(Color::Black),
        ];
        let mut occupied =
            board.occupied() ^ Bitboard::from_square(from) ^ Bitboard::from_square(to);
        let mut attackers = self.attackers(to, occupied);
        let mut side = self.side;
        // Whether the side that made the last capture keeps the threshold.
        let mut wins = true;
        loop {
            side = !side;
            attackers &= occupied;
            let mut candidates = attackers & board.occupied_by(side);
            let (blockers, pinners) = pins[side as usize];
            if !(pinners & occupied).is_empty() {
                candidates &= !blockers;
            }
            if candidates.is_empty() {
                break;
            }
            wins = !wins;
            let Some((kind, mut set)) = ORDER
                .into_iter()
                .map(|kind| (kind, candidates & board.of_kind(kind)))
                .find(|(_, set)| !set.is_empty())
            else {
                break;
            };
            if kind == PieceKind::King {
                // The king may capture only if the opponent has nothing left to recapture with.
                return if (attackers & !board.occupied_by(side)).is_empty() {
                    wins
                } else {
                    !wins
                };
            }
            swap = kind.value_hint() - swap;
            if swap < i32::from(wins) {
                break;
            }
            if let Some(sq) = set.pop_lsb() {
                occupied ^= Bitboard::from_square(sq);
            }
            if matches!(kind, PieceKind::Pawn | PieceKind::Bishop | PieceKind::Queen) {
                attackers |= attacks::bishop_attacks(to, occupied) & diagonal;
            }
            if matches!(kind, PieceKind::Rook | PieceKind::Queen) {
                attackers |= attacks::rook_attacks(to, occupied) & straight;
            }
        }
        wins
    }
}

#[cfg(test)]
mod tests {
    //! `see_ge` on hand-picked exchanges with a known result, and against a slow exchange search
    //! that plays the captures with `make_move` (ADR 0022).

    use proptest::prelude::*;

    use super::*;
    use crate::board_state::BoardState;
    use crate::position::All;
    use crate::types::{CastlingRights, MoveList, Piece, Rank, Square};

    /// The exchange value of the UCI move `uci` in the position `fen`, found as the largest
    /// threshold `see_ge` accepts.
    fn see(fen: &str, uci: &str) -> i32 {
        let position = Position::from_fen(fen).unwrap_or_else(|err| panic!("{fen}: {err}"));
        let mv = position
            .parse_uci_move(uci)
            .unwrap_or_else(|err| panic!("{uci} in {fen}: {err}"));
        let value = (-2000..=2000)
            .rev()
            .find(|&threshold| position.see_ge(mv, threshold))
            .unwrap_or(i32::MIN);
        assert!(!position.see_ge(mv, value + 1), "see_ge is not monotonic");
        value
    }

    /// A rook takes an undefended pawn.
    #[test]
    fn free_pawn() {
        assert_eq!(
            see("1k1r4/1pp4p/p7/4p3/8/P5P1/1PP4P/2K1R3 w - - 0 1", "e1e5"),
            100
        );
    }

    /// A long exchange with x-rays on both sides: knight takes pawn, knight recaptures, rook, the
    /// bishop with the queen behind it, and so on; the best stop leaves White 200 down.
    #[test]
    fn long_exchange_with_x_rays() {
        assert_eq!(
            see(
                "1k1r3q/1ppn3p/p4b2/4p3/8/P2N2P1/1PP1R1BP/2K1Q3 w - - 0 1",
                "d3e5"
            ),
            -200
        );
    }

    /// The rook behind the capturing rook recaptures through it.
    #[test]
    fn battery() {
        assert_eq!(see("3rk3/8/8/3p4/8/8/3R4/3RK3 w - - 0 1", "d2d5"), 100);
    }

    /// A defender pinned to its king does not recapture while the pinner stands.
    #[test]
    fn pinned_defender() {
        assert_eq!(see("8/R1n1k3/8/3p4/8/8/8/K2Q4 w - - 0 1", "d1d5"), 100);
    }

    /// Taking a defended piece with a more valuable one loses the difference.
    #[test]
    fn defended_piece() {
        assert_eq!(see("4k3/8/2p5/3n4/8/8/8/3QK3 w - - 0 1", "d1d5"), 300 - 900);
    }

    /// A king capture counts only if nothing can recapture.
    #[test]
    fn king_captures() {
        assert_eq!(see("4k3/8/8/8/8/8/3p4/4K3 w - - 0 1", "e1d2"), 100);
    }

    /// The defending king recaptures when nothing else defends the square.
    #[test]
    fn king_recaptures_an_undefended_square() {
        assert_eq!(see("8/8/4k3/3p4/8/8/8/3RK3 w - - 0 1", "d1d5"), 100 - 500);
    }

    /// The defending king does not recapture onto a square that a slider still defends through the
    /// capturing piece.
    #[test]
    fn king_does_not_recapture_onto_a_defended_square() {
        assert_eq!(see("8/8/4k3/3p4/8/8/3R4/3RK3 w - - 0 1", "d2d5"), 100);
    }

    /// The bishop behind the recapturing pawn joins when the pawn leaves, so the rook cannot take
    /// back: the pawn wins the knight for a pawn.
    #[test]
    fn x_ray_behind_a_pawn() {
        assert_eq!(
            see("7k/6b1/5p2/4n3/3P4/8/8/K3R3 w - - 0 1", "d4e5"),
            300 - 100
        );
    }

    /// The knight of the side to move, pinned to its king, does not recapture: the rook loses
    /// itself for a pawn.
    #[test]
    fn pinned_attacker_of_the_side_to_move() {
        assert_eq!(
            see("4k3/8/4p3/3p4/1b6/2N5/8/3RK3 w - - 0 1", "d1d5"),
            100 - 500
        );
    }

    /// The pawn takes the bishop that pins the black bishop; with the pinner gone, the bishop
    /// recaptures, so the knight does not take back.
    #[test]
    fn pinned_piece_recaptures_after_its_pinner_is_taken() {
        assert_eq!(see("4k3/3b4/p7/1B6/8/2N5/8/4K3 b - - 0 1", "a6b5"), 300);
    }

    /// The pawn recaptures before the knight: after exd5 and cxd5 the knight can only win back a
    /// pawn. Taking with the knight first would let cxd5 win it, so the rook would lose less.
    #[test]
    fn pawn_recaptures_before_the_knight() {
        assert_eq!(
            see("6k1/8/4pn2/3p4/2P5/8/8/K2R4 w - - 0 1", "d1d5"),
            100 - 500
        );
    }

    /// Of two rooks that can take, SEE takes with the one on the lower square, c3, which lets the
    /// white rook behind it in; taking with the rook on g6 would win the bishop outright.
    #[test]
    fn equal_attackers_go_from_the_lowest_square() {
        assert_eq!(see("8/8/6r1/k7/8/1Rr5/5B1K/8 w - - 0 1", "f2g3"), 0);
    }

    /// Pins work per side: Qxc5 moves the queen that pins d6, but the queen on f7 still pins e7,
    /// so d6 is left out too and SEE says +100, although the legal reply dxc5 wins the queen
    /// (ADR 0022).
    #[test]
    fn a_pin_by_another_piece_keeps_every_pinned_piece_out() {
        assert_eq!(
            see(
                "8/1p1knQp1/3p2N1/1Pp5/2BQ3P/1q2Pnp1/P5P1/nb2R2K w - - 6 23",
                "d4c5"
            ),
            100
        );
    }

    /// A slider aimed at the king through a piece of its own side pins nothing: the rook on h8
    /// stands behind the white knight on g8, so once Qxc5 moves the queen that pins d7, the knight
    /// on d7 recaptures and the queen is lost for a pawn.
    #[test]
    fn a_slider_behind_its_own_piece_is_no_pinner() {
        assert_eq!(
            see("4k1NR/3n4/8/1Qp5/8/8/8/K7 w - - 0 1", "b5c5"),
            100 - 900
        );
    }

    /// Castling, en passant and promotions, with and without a capture, are an exchange worth 0.
    #[test]
    fn special_moves_are_worth_zero() {
        assert_eq!(see("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1"), 0);
        assert_eq!(see("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", "e5d6"), 0);
        assert_eq!(see("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", "a7a8q"), 0);
        assert_eq!(see("r3k3/1P6/8/8/8/8/8/4K3 w - - 0 1", "b7a8q"), 0);
        assert_eq!(see("r3k3/1P6/8/8/8/8/8/4K3 w - - 0 1", "b7a8n"), 0);
    }

    /// A move that captures nothing is worth 0 on a safe square and loses the piece on one a pawn
    /// attacks.
    #[test]
    fn quiet_moves() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        assert_eq!(see(start, "g1f3"), 0);
        assert_eq!(see("4k3/8/8/3p4/8/2N5/8/4K3 w - - 0 1", "c3e4"), -300);
    }

    /// What the side to move gets from the captures on `to`: it may stop, or capture with its
    /// least valuable piece that can legally take on `to`, the one on the lowest square of several
    /// of a kind, and then face the best reply. Plays every capture with `make_move`, so x-rays,
    /// legality and the material come from the move generator and the board, not from `see_ge`.
    ///
    /// Choosing the best capturing piece instead would not match `see_ge`: of two rooks that can
    /// take, the one whose departure frees no x-ray may be better, and SEE does not look ahead to
    /// see that.
    fn exchange(position: &mut Position, to: Square) -> i32 {
        let gain = position
            .piece_on(to)
            .map_or(0, |piece| piece.kind().value_hint());
        let mut moves = MoveList::new();
        position.generate::<All>(&mut moves);
        let least_valuable = moves.iter().filter(|mv| mv.to() == to).min_by_key(|mv| {
            let kind = position.piece_on(mv.from()).map(Piece::kind);
            (kind.map(|kind| kind as u8), mv.from().index())
        });
        let Some(mv) = least_valuable else {
            return 0;
        };
        position.make_move(mv);
        let value = gain - exchange(position, to);
        position.unmake_move();
        value.max(0)
    }

    /// The material `mv` wins: what it captures, less the best the opponent then gets on its
    /// destination square.
    fn slow_see(position: &mut Position, mv: Move) -> i32 {
        let gain = position
            .piece_on(mv.to())
            .map_or(0, |piece| piece.kind().value_hint());
        position.make_move(mv);
        let value = gain - exchange(position, mv.to());
        position.unmake_move();
        value
    }

    /// Whether a slider of `kind` on `sq` lies on a line through `target`, whatever stands
    /// between.
    fn on_a_line(kind: PieceKind, sq: Square, target: Square) -> bool {
        let empty = Bitboard::EMPTY;
        let lines = match kind {
            PieceKind::Bishop => attacks::bishop_attacks(sq, empty),
            PieceKind::Rook => attacks::rook_attacks(sq, empty),
            PieceKind::Queen => {
                attacks::bishop_attacks(sq, empty) | attacks::rook_attacks(sq, empty)
            }
            PieceKind::Pawn | PieceKind::Knight | PieceKind::King => empty,
        };
        lines.contains(target)
    }

    /// A position with both kings on `kings` and the `pieces` that fit: none on an occupied square,
    /// no pawn on the first or eighth rank, and no slider on a line through the enemy king. So no
    /// piece is ever pinned and no capture uncovers a check, the cases where `see_ge` and a legal
    /// exchange may differ (ADR 0022). `None` if both kings share a square, the position breaks
    /// a rule of ADR 0018, or the side to move is in check.
    fn quiet_board(
        kings: (Square, Square),
        pieces: &[(PieceKind, Color, Square)],
        side: Color,
    ) -> Option<Position> {
        if kings.0 == kings.1 {
            return None;
        }
        let mut board = BoardState::empty();
        board.put(kings.0, Piece::new(Color::White, PieceKind::King));
        board.put(kings.1, Piece::new(Color::Black, PieceKind::King));
        for &(kind, color, sq) in pieces {
            let enemy_king = if color == Color::White {
                kings.1
            } else {
                kings.0
            };
            let back_rank = matches!(sq.rank(), Rank::R1 | Rank::R8);
            if board.piece_on(sq).is_some()
                || (kind == PieceKind::Pawn && back_rank)
                || on_a_line(kind, sq, enemy_king)
            {
                continue;
            }
            board.put(sq, Piece::new(color, kind));
        }
        let position = Position::assemble(board, side, CastlingRights::NONE, None, 0, 1);
        position.check_rules().ok()?;
        let position = position.completed();
        (!position.in_check()).then_some(position)
    }

    /// A square of the board.
    fn any_square() -> impl Strategy<Value = Square> {
        (0_u8..64).prop_map(Square::from_low_bits)
    }

    /// A piece other than a king, its color and its square.
    fn any_piece() -> impl Strategy<Value = (PieceKind, Color, Square)> {
        let kinds = prop::sample::select(
            &[
                PieceKind::Pawn,
                PieceKind::Knight,
                PieceKind::Bishop,
                PieceKind::Rook,
                PieceKind::Queen,
            ][..],
        );
        let colors = prop::sample::select(&[Color::White, Color::Black][..]);
        (kinds, colors, any_square())
    }

    proptest! {
        #![proptest_config(crate::test_support::config())]

        /// On boards without pins and discovered checks, `see_ge` agrees with the slow exchange
        /// search for every ordinary move off the first and eighth ranks and every threshold
        /// (ADR 0022).
        #[test]
        fn see_ge_matches_the_exchange_search(
            kings in (any_square(), any_square()),
            pieces in prop::collection::vec(any_piece(), 2..12),
            side in prop::sample::select(&[Color::White, Color::Black][..]),
        ) {
            let position = quiet_board(kings, &pieces, side);
            prop_assume!(position.is_some());
            let Some(mut position) = position else { return Ok(()) };
            let mut moves = MoveList::new();
            position.generate::<All>(&mut moves);
            for mv in &moves {
                if mv.kind() != MoveKind::Normal || matches!(mv.to().rank(), Rank::R1 | Rank::R8) {
                    continue;
                }
                let value = slow_see(&mut position, mv);
                for threshold in (-1000..=1000).step_by(50).chain([value, value + 1]) {
                    prop_assert_eq!(
                        position.see_ge(mv, threshold),
                        value >= threshold,
                        "{} in {}: exchange {}, threshold {}",
                        mv, position.to_fen(), value, threshold
                    );
                }
            }
        }
    }
}
