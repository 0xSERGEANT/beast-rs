//! Static exchange evaluation (ADR 0007): [`Position::see_ge`] plays out the captures on one square,
//! each side recapturing with its least valuable attacker, and compares the material result with a
//! threshold. Sliders behind the capturing pieces join in as the pieces in front leave (x-rays),
//! which is why SEE lives next to the bitboards.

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
    /// Either side may stop capturing when going on would lose material. Pieces pinned to their
    /// king do not take part while their pinner is on the board. Castling, en passant and
    /// promotions count as an exchange worth 0.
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
    //! `see_ge` on hand-picked exchanges with a known result (ADR 0007).

    use super::*;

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

    /// Castling, en passant and promotions are an exchange worth 0.
    #[test]
    fn special_moves_are_worth_zero() {
        assert_eq!(see("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1"), 0);
        assert_eq!(see("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", "e5d6"), 0);
        assert_eq!(see("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", "a7a8q"), 0);
    }
}
