//! Legal move generation by category (ADR 0006, ADR 0017): [`Position::generate`] with
//! [`Captures`], [`Quiets`], [`Evasions`] or [`All`], and the checks for moves that do not come
//! from the generator: [`Position::is_legal`], [`Position::gives_check`],
//! [`Position::is_capture`], [`Position::is_capture_stage`] and [`Position::captured_piece`].
//!
//! Every generated move is legal. Pieces pinned to their king move only along the pin line; in
//! check, other pieces move only onto the checking line or the checker, and in double check only
//! the king moves. King moves and en passant captures are tested by looking at the attacks on the
//! king after the move.

use super::fen::castling_squares;
use super::{Position, piece_attacks};
use crate::attacks;
use crate::bitboard::Bitboard;
use crate::types::{Color, File, Move, MoveKind, MoveList, Piece, PieceKind, Rank, Side, Square};

/// The private half of [`GenKind`]: it seals the trait and tells the generator what a category
/// holds.
mod sealed {
    /// Implemented only by the categories of this module, so no other crate can add one.
    pub trait Sealed {
        /// Whether the category holds captures, en passant included, and queen promotions.
        const NOISY: bool;
        /// Whether the category holds every other move: quiet moves, castling and the weaker
        /// promotions without a capture.
        const QUIET: bool;
        /// Whether the category may be asked for only in check.
        const IN_CHECK_ONLY: bool;
    }
}

/// A category of legal moves for [`Position::generate`]: [`Captures`], [`Quiets`],
/// [`Evasions`] or [`All`]. Sealed: the categories are fixed by ADR 0017.
pub trait GenKind: sealed::Sealed {}

/// Captures, en passant and captures that promote included, and promotions to a queen without a
/// capture.
///
/// The name follows the main content: a queen promotion without a capture is in this category,
/// but [`Position::is_capture`] is false for it. [`Position::is_capture_stage`] tells for any
/// legal move whether it is in this category (ADR 0023).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Captures;

/// Every legal move that is not in [`Captures`]: quiet moves, castling, and promotions to a
/// knight, bishop or rook without a capture.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Quiets;

/// Every legal move of a side in check. Asking for it when not in check fails a `debug_assert!`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Evasions;

/// Every legal move: [`Captures`] and [`Quiets`] together.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct All;

impl sealed::Sealed for Captures {
    const NOISY: bool = true;
    const QUIET: bool = false;
    const IN_CHECK_ONLY: bool = false;
}

impl sealed::Sealed for Quiets {
    const NOISY: bool = false;
    const QUIET: bool = true;
    const IN_CHECK_ONLY: bool = false;
}

impl sealed::Sealed for Evasions {
    const NOISY: bool = true;
    const QUIET: bool = true;
    const IN_CHECK_ONLY: bool = true;
}

impl sealed::Sealed for All {
    const NOISY: bool = true;
    const QUIET: bool = true;
    const IN_CHECK_ONLY: bool = false;
}

impl GenKind for Captures {}
impl GenKind for Quiets {}
impl GenKind for Evasions {}
impl GenKind for All {}

impl Position {
    /// Appends the legal moves of category `G` to `out`.
    ///
    /// ```
    /// use beast_core::position::{All, Position};
    /// use beast_core::types::MoveList;
    ///
    /// let mut moves = MoveList::new();
    /// Position::startpos().generate::<All>(&mut moves);
    /// assert_eq!(moves.len(), 20);
    /// ```
    pub fn generate<G: GenKind>(&self, out: &mut MoveList) {
        debug_assert!(
            !G::IN_CHECK_ONLY || self.in_check(),
            "Evasions is for positions in check"
        );
        self.generate_moves(out, G::NOISY, G::QUIET);
    }

    /// Whether `mv` is legal here. For moves that do not come from the generator of this
    /// position, such as a move from the transposition table or a killer move; any `Move` value is
    /// accepted.
    #[must_use]
    pub fn is_legal(&self, mv: Move) -> bool {
        let mut moves = MoveList::new();
        self.generate_moves(&mut moves, true, true);
        moves.iter().any(|legal| legal == mv)
    }

    /// Whether the legal move `mv` checks the opponent's king, directly or by uncovering a line.
    ///
    /// `mv` must be legal in this position; nothing is checked, and for any other move the answer
    /// is unspecified (ADR 0021). [`Position::is_legal`] accepts any move.
    #[must_use]
    pub fn gives_check(&self, mv: Move) -> bool {
        let us = self.side;
        let Some(piece) = self.board.piece_on(mv.from()) else {
            return false;
        };
        let (from, to) = (
            Bitboard::from_square(mv.from()),
            Bitboard::from_square(mv.to()),
        );
        let placed = mv.promotion().unwrap_or(piece.kind());
        let mut occupied = (self.board.occupied() ^ from) | to;
        let mut rook_move = Bitboard::EMPTY;
        match mv.kind() {
            MoveKind::EnPassant => {
                occupied ^=
                    Bitboard::from_square(Square::from_coords(mv.to().file(), mv.from().rank()));
            }
            MoveKind::Castling => {
                let (rook_from, rook_to) = super::make::castling_rook(mv.to());
                rook_move = Bitboard::from_square(rook_from) | Bitboard::from_square(rook_to);
                occupied ^= rook_move;
            }
            MoveKind::Normal | MoveKind::Promotion => {}
        }
        // The pieces of each kind of the moving side after the move.
        let after = |kind: PieceKind| {
            let mut set = self.board.pieces(us, kind);
            if piece.kind() == kind {
                set ^= from;
            }
            if placed == kind {
                set |= to;
            }
            if kind == PieceKind::Rook {
                set ^= rook_move;
            }
            set
        };
        let king = self.king(!us);
        let queens = after(PieceKind::Queen);
        let checkers = (attacks::pawn_attacks(!us, king) & after(PieceKind::Pawn))
            | (attacks::knight_attacks(king) & after(PieceKind::Knight))
            | (attacks::bishop_attacks(king, occupied) & (after(PieceKind::Bishop) | queens))
            | (attacks::rook_attacks(king, occupied) & (after(PieceKind::Rook) | queens));
        !checkers.is_empty()
    }

    /// Whether `mv` captures a piece: en passant always does, castling never does, any other move
    /// does when its destination is occupied.
    ///
    /// A queen promotion without a capture is not a capture, although [`Captures`] holds it;
    /// [`Position::is_capture_stage`] answers for the category.
    ///
    /// `mv` must be legal in this position; nothing is checked, and for any other move the answer
    /// is unspecified (ADR 0021): `e1d1` in the starting position counts as a capture.
    /// [`Position::is_legal`] accepts any move.
    #[must_use]
    pub fn is_capture(&self, mv: Move) -> bool {
        self.captured_piece(mv).is_some()
    }

    /// Whether [`Position::generate`] puts `mv` in [`Captures`]: `mv` captures, en passant and
    /// captures that promote included, or promotes to a queen (ADR 0023). The search uses it to
    /// tell the moves of the capture stage from the quiet ones, for example to pick a history
    /// table.
    ///
    /// `mv` must be legal in this position; nothing is checked, and for any other move the answer
    /// is unspecified (ADR 0021). [`Position::is_legal`] accepts any move.
    #[must_use]
    pub fn is_capture_stage(&self, mv: Move) -> bool {
        self.is_capture(mv) || mv.promotion() == Some(PieceKind::Queen)
    }

    /// The kind of the piece `mv` captures, if any.
    ///
    /// `mv` must be legal in this position; nothing is checked, and for any other move the answer
    /// is unspecified (ADR 0021). [`Position::is_legal`] accepts any move.
    #[must_use]
    pub fn captured_piece(&self, mv: Move) -> Option<PieceKind> {
        match mv.kind() {
            MoveKind::EnPassant => Some(PieceKind::Pawn),
            MoveKind::Castling => None,
            MoveKind::Normal | MoveKind::Promotion => self.board.piece_on(mv.to()).map(Piece::kind),
        }
    }

    /// Appends the legal moves to `out`: the noisy ones (captures and queen promotions) if
    /// `noisy`, all others if `quiet`.
    fn generate_moves(&self, out: &mut MoveList, noisy: bool, quiet: bool) {
        let us = self.side;
        let own = self.board.occupied_by(us);
        let enemy = self.board.occupied_by(!us);
        let occupied = own | enemy;
        let king = self.king(us);
        let mut targets = Bitboard::EMPTY;
        if noisy {
            targets |= enemy;
        }
        if quiet {
            targets |= !occupied;
        }

        let without_king = occupied ^ Bitboard::from_square(king);
        let mut king_targets = attacks::king_attacks(king) & targets;
        while let Some(to) = king_targets.pop_lsb() {
            if (self.attackers(to, without_king) & enemy).is_empty() {
                out.push(Move::new(king, to));
            }
        }
        let checkers = self.state.checkers;
        if checkers.count() > 1 {
            return;
        }
        if quiet && checkers.is_empty() {
            self.generate_castling(out);
        }

        let mut first_checker = checkers;
        let check_mask = first_checker.pop_lsb().map_or(!Bitboard::EMPTY, |checker| {
            Bitboard::between(king, checker) | Bitboard::from_square(checker)
        });
        let pinned = self.blockers(us) & own;
        let legal = Legality {
            king,
            check_mask,
            pinned,
        };
        for kind in [
            PieceKind::Knight,
            PieceKind::Bishop,
            PieceKind::Rook,
            PieceKind::Queen,
        ] {
            let mut pieces = self.board.pieces(us, kind);
            while let Some(from) = pieces.pop_lsb() {
                let mut to_set =
                    piece_attacks(Piece::new(us, kind), from, occupied) & targets & check_mask;
                if pinned.contains(from) {
                    to_set &= Bitboard::line(king, from);
                }
                while let Some(to) = to_set.pop_lsb() {
                    out.push(Move::new(from, to));
                }
            }
        }
        self.generate_pawn_moves(out, noisy, quiet, &legal);
    }

    /// Appends the legal pawn moves: pushes, double steps, captures, promotions and en passant.
    fn generate_pawn_moves(&self, out: &mut MoveList, noisy: bool, quiet: bool, legal: &Legality) {
        let us = self.side;
        let pawns = self.board.pieces(us, PieceKind::Pawn);
        let enemy = self.board.occupied_by(!us);
        let empty = !self.board.occupied();
        // Square index steps of a push, a capture toward the a-file and one toward the h-file.
        let (up, up_west, up_east, double_rank, last_rank) = match us {
            Color::White => (8, 7, 9, Rank::R3, Rank::R8),
            Color::Black => (-8, -9, -7, Rank::R6, Rank::R1),
        };
        let forward = |set: Bitboard| match us {
            Color::White => set.north(),
            Color::Black => set.south(),
        };
        let last = Bitboard::rank(last_rank);
        let single = forward(pawns) & empty;
        let double = forward(single & Bitboard::rank(double_rank)) & empty;
        let captures = [
            (forward(pawns).west() & enemy, up_west),
            (forward(pawns).east() & enemy, up_east),
        ];

        if quiet {
            legal.push(out, single & !last, up, &[]);
            legal.push(out, double, 2 * up, &[]);
            legal.push(
                out,
                single & last,
                up,
                &[PieceKind::Knight, PieceKind::Bishop, PieceKind::Rook],
            );
        }
        if noisy {
            legal.push(out, single & last, up, &[PieceKind::Queen]);
            for (targets, step) in captures {
                legal.push(out, targets & !last, step, &[]);
                legal.push(
                    out,
                    targets & last,
                    step,
                    &[
                        PieceKind::Queen,
                        PieceKind::Knight,
                        PieceKind::Rook,
                        PieceKind::Bishop,
                    ],
                );
            }
            if let Some(target) = self.state.en_passant {
                let mut en_passant = attacks::pawn_attacks(!us, target) & pawns;
                while let Some(from) = en_passant.pop_lsb() {
                    if self.en_passant_capture_is_safe(from, target) {
                        out.push(Move::new_en_passant(from, target));
                    }
                }
            }
        }
    }

    /// Appends the castling moves the side to move may play: the right is kept, the squares
    /// between king and rook are empty, and the king is not in check and does not pass or land on
    /// an attacked square. Called only when not in check.
    fn generate_castling(&self, out: &mut MoveList) {
        let us = self.side;
        let occupied = self.board.occupied();
        let enemy = self.board.occupied_by(!us);
        for side in [Side::King, Side::Queen] {
            if !self.state.castling.has(us, side) {
                continue;
            }
            let (king, rook) = castling_squares(us, side);
            if !(Bitboard::between(king, rook) & occupied).is_empty() {
                continue;
            }
            let (passed, landing) = match side {
                Side::King => (File::F, File::G),
                Side::Queen => (File::D, File::C),
            };
            let rank = king.rank();
            let safe = [passed, landing].into_iter().all(|file| {
                let sq = Square::from_coords(file, rank);
                (self.attackers(sq, occupied) & enemy).is_empty()
            });
            if safe {
                out.push(Move::new_castling(king, Square::from_coords(landing, rank)));
            }
        }
    }
}

/// What a non-king move of the side to move must respect to be legal.
struct Legality {
    /// The king of the side to move.
    king: Square,
    /// The squares a move must reach when in check: the checker and the line to it; every square
    /// when not in check.
    check_mask: Bitboard,
    /// The pieces of the side to move pinned to their king.
    pinned: Bitboard,
}

impl Legality {
    /// Appends the pawn moves to each legal square of `targets`, from the square `step` indices
    /// behind it; one move per piece of `promotions`, or a plain move if it is empty.
    fn push(&self, out: &mut MoveList, targets: Bitboard, step: i8, promotions: &[PieceKind]) {
        let mut targets = targets & self.check_mask;
        while let Some(to) = targets.pop_lsb() {
            let from = Square::from_low_bits(to.index().wrapping_add_signed(-step));
            if self.pinned.contains(from) && !Bitboard::line(self.king, from).contains(to) {
                continue;
            }
            if promotions.is_empty() {
                out.push(Move::new(from, to));
            }
            for &kind in promotions {
                if let Some(mv) = Move::new_promotion(from, to, kind) {
                    out.push(mv);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! The categories against each other, the legality test against the generator, the move
    //! queries against making the move, and random games that check every invariant of the
    //! Position API.

    use std::collections::HashSet;

    use proptest::prelude::*;

    use super::*;
    use crate::position::LastChange;

    /// Positions with every kind of move: the starting position, Kiwipete, positions 3 to 6 of
    /// the Chess Programming Wiki perft page, a position in check, one in double check, and one
    /// with promotions.
    const POSITIONS: [&str; 9] = [
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
        "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
        "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
        "4k3/8/8/8/1b6/8/3P4/R3K2R w KQ - 0 1",
        "4k3/8/8/8/1b6/8/8/4K2r w - - 0 1",
        "1r2k3/P1P5/8/8/8/8/6p1/4K2R b K - 0 1",
    ];

    /// The position of `fen`, which the tests know to be valid.
    fn position(fen: &str) -> Position {
        Position::from_fen(fen).unwrap_or_else(|err| panic!("{fen}: {err}"))
    }

    /// The moves of category `G` as a set.
    fn moves<G: GenKind>(position: &Position) -> HashSet<Move> {
        let mut list = MoveList::new();
        position.generate::<G>(&mut list);
        let set: HashSet<Move> = list.iter().collect();
        assert_eq!(set.len(), list.len(), "{position:?} generates a move twice");
        set
    }

    /// The UCI move `uci`, which the tests know to be legal in `position`.
    fn uci(position: &Position, uci: &str) -> Move {
        position
            .parse_uci_move(uci)
            .unwrap_or_else(|err| panic!("{uci} in {position:?}: {err}"))
    }

    /// Every value of [`Move`]: all 65,536 bit patterns, including moves with stray promotion bits
    /// that no constructor builds (ADR 0025).
    fn every_move() -> impl Iterator<Item = Move> {
        (0..=u16::MAX).map(Move::from_bits)
    }

    /// Asserts what ADR 0017 promises for `position`: `Captures` and `Quiets` do not overlap and
    /// give `All`, `Captures` holds exactly the captures and queen promotions, which are the moves
    /// `is_capture_stage` accepts (ADR 0023), and in check `Evasions` gives `All`.
    fn assert_categories(position: &Position) {
        let all = moves::<All>(position);
        let captures = moves::<Captures>(position);
        let quiets = moves::<Quiets>(position);
        assert!(captures.is_disjoint(&quiets), "{position:?}");
        assert_eq!(&captures | &quiets, all, "{position:?}");
        for &mv in &all {
            let noisy = position.is_capture(mv) || mv.promotion() == Some(PieceKind::Queen);
            assert_eq!(captures.contains(&mv), noisy, "{mv} in {position:?}");
            assert_eq!(
                position.is_capture_stage(mv),
                captures.contains(&mv),
                "{mv} in {position:?}"
            );
        }
        if position.in_check() {
            assert_eq!(moves::<Evasions>(position), all, "{position:?}");
        }
    }

    /// The categories split the moves as ADR 0017 says.
    #[test]
    fn categories_split_the_legal_moves() {
        for fen in POSITIONS {
            assert_categories(&position(fen));
        }
    }

    /// Promotions without a capture: the queen in `Captures`, the other three in `Quiets`.
    #[test]
    fn promotions_by_category() {
        let position = position("4k3/1P6/8/8/8/8/8/4K3 w - - 0 1");
        let uci: HashSet<String> = moves::<Captures>(&position)
            .iter()
            .map(|mv| mv.to_uci())
            .collect();
        assert_eq!(uci, HashSet::from(["b7b8q".to_owned()]));
        let quiet_promotions = moves::<Quiets>(&position)
            .iter()
            .filter(|mv| mv.promotion().is_some())
            .count();
        assert_eq!(quiet_promotions, 3);
    }

    /// In double check only the king moves; in single check other pieces block or capture.
    #[test]
    fn evasions() {
        let double = position("4k3/8/8/8/1b6/8/8/4K2r w - - 0 1");
        assert!(
            moves::<Evasions>(&double)
                .iter()
                .all(|mv| mv.from() == double.king_square(Color::White))
        );
        let single = position("4k3/8/8/8/1b6/8/8/R3K3 w - - 0 1");
        let blocks: HashSet<String> = moves::<Evasions>(&single)
            .iter()
            .filter(|mv| mv.from() != single.king_square(Color::White))
            .map(|mv| mv.to_uci())
            .collect();
        assert!(
            blocks.is_empty(),
            "the rook on a1 cannot reach the b4-e1 line: {blocks:?}"
        );
        let blockable = position("4k3/8/8/8/1b6/8/R7/4K3 w - - 0 1");
        let blocks: HashSet<String> = moves::<Evasions>(&blockable)
            .iter()
            .filter(|mv| mv.from() != blockable.king_square(Color::White))
            .map(|mv| mv.to_uci())
            .collect();
        assert_eq!(blocks, HashSet::from(["a2d2".to_owned()]));
    }

    /// Castling needs the right, empty squares between king and rook, and safe squares for the
    /// king; the b-file square may be attacked.
    #[test]
    fn castling_conditions() {
        let castles = |fen: &str| -> HashSet<String> {
            moves::<Quiets>(&position(fen))
                .iter()
                .filter(|mv| mv.kind() == MoveKind::Castling)
                .map(|mv| mv.to_uci())
                .collect()
        };
        let both = HashSet::from(["e1g1".to_owned(), "e1c1".to_owned()]);
        assert_eq!(castles("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1"), both);
        assert_eq!(castles("1r2k3/8/8/8/8/8/8/R3K2R w KQ - 0 1"), both);
        assert_eq!(
            castles("5rk1/8/8/8/8/8/8/R3K2R w KQ - 0 1"),
            HashSet::from(["e1c1".to_owned()])
        );
        assert_eq!(
            castles("4k3/8/8/8/8/8/8/RN2K2R w KQ - 0 1"),
            HashSet::from(["e1g1".to_owned()])
        );
        assert!(castles("4k3/8/8/8/8/8/8/R3K2R w - - 0 1").is_empty());
        // In check: no castling at all.
        assert!(castles("4k3/8/8/8/8/8/4r3/R3K2R w KQ - 0 1").is_empty());
        // The d1 square the king passes is attacked.
        assert_eq!(
            castles("3rk3/8/8/8/8/8/8/R3K2R w KQ - 0 1"),
            HashSet::from(["e1g1".to_owned()])
        );
    }

    /// `is_legal` accepts exactly the generated moves among every possible move value, so a legal
    /// move with stray promotion bits is rejected.
    #[test]
    fn is_legal_matches_the_generator() {
        for fen in POSITIONS {
            let position = position(fen);
            let legal: HashSet<Move> = every_move().filter(|&mv| position.is_legal(mv)).collect();
            assert_eq!(legal, moves::<All>(&position), "{fen}");
        }
    }

    /// A legal move with stray promotion bits decodes to the same fields but is not legal
    /// (ADR 0025).
    #[test]
    fn stray_promotion_bits_make_a_move_illegal() {
        let position = Position::startpos();
        let mv = uci(&position, "e2e4");
        let stray = Move::from_bits(mv.bits() | 0b11 << 14);
        assert_eq!(
            (stray.from(), stray.to(), stray.kind()),
            (mv.from(), mv.to(), mv.kind())
        );
        assert!(position.is_legal(mv));
        assert!(!position.is_legal(stray));
    }

    /// `is_capture_stage` and `is_capture` on each kind of move: they differ only on a queen
    /// promotion without a capture (ADR 0023).
    #[test]
    fn capture_stage_by_kind_of_move() {
        let position = position("r3k3/1P6/8/3pP3/8/8/8/4K2R w Kq d6 0 1");
        for (uci, capture, capture_stage) in [
            ("b7b8q", false, true),
            ("b7b8n", false, false),
            ("b7a8n", true, true),
            ("b7a8q", true, true),
            ("e5d6", true, true),
            ("e5e6", false, false),
            ("e1g1", false, false),
        ] {
            let mv = self::uci(&position, uci);
            assert_eq!(position.is_capture(mv), capture, "{uci}");
            assert_eq!(position.is_capture_stage(mv), capture_stage, "{uci}");
            assert_eq!(
                moves::<Captures>(&position).contains(&mv),
                capture_stage,
                "{uci}"
            );
        }
    }

    /// `gives_check`, `is_capture` and `captured_piece` agree with what making the move does.
    #[test]
    fn move_queries_match_making_the_move() {
        for fen in POSITIONS {
            let mut position = position(fen);
            for mv in moves::<All>(&position) {
                let gives_check = position.gives_check(mv);
                let captured = position.captured_piece(mv);
                position.make_move(mv);
                assert_eq!(position.in_check(), gives_check, "{mv} in {fen}");
                let LastChange::Move { captured: made, .. } = position.state.last_change else {
                    panic!("make_move({mv}) did not record a move in {fen}");
                };
                assert_eq!(made.map(Piece::kind), captured, "{mv} in {fen}");
                position.unmake_move();
            }
        }
    }

    /// Discovered checks, checks by the castling rook and by en passant are seen.
    #[test]
    fn special_checks() {
        let discovered = position("4k3/8/8/8/4N3/8/8/4RK2 w - - 0 1");
        assert!(discovered.gives_check(uci(&discovered, "e4c5")));
        let castle = position("5k2/8/8/8/8/8/8/4K2R w K - 0 1");
        assert!(castle.gives_check(uci(&castle, "e1g1")));
        let en_passant = position("8/8/8/1k1pP2R/8/8/8/4K3 w - d6 0 1");
        assert!(en_passant.gives_check(uci(&en_passant, "e5d6")));
        let promotion = position("3k4/1P6/8/8/8/8/8/4K3 w - - 0 1");
        assert!(promotion.gives_check(uci(&promotion, "b7b8q")));
        assert!(!promotion.gives_check(uci(&promotion, "b7b8n")));
    }

    /// One random game from one of [`POSITIONS`]: the start and a move choice per ply.
    fn game() -> impl Strategy<Value = (usize, Vec<usize>)> {
        (
            0..POSITIONS.len(),
            prop::collection::vec(any::<usize>(), 0..40),
        )
    }

    proptest! {
        #![proptest_config(crate::types::proptest::config())]

        /// Along random games every position keeps the invariants of the Position API: the
        /// categories split its moves, its FEN reads back as the same position and prints as the
        /// same string (ADR 0019), the move queries agree with making the
        /// move, and taking every move back restores each earlier position bit for bit.
        #[test]
        fn random_games_keep_the_invariants((start, choices) in game()) {
            let mut position = position(POSITIONS[start]);
            let mut before = Vec::new();
            for choice in choices {
                assert_categories(&position);
                let fen = position.to_fen();
                let parsed = Position::from_fen(&fen);
                prop_assert_eq!(parsed.as_ref().map(Position::to_fen), Ok(fen));
                prop_assert_eq!(parsed, Ok(position.clone()));
                let mut list = MoveList::new();
                position.generate::<All>(&mut list);
                let Some(mv) = list.iter().nth(choice % list.len().max(1)) else {
                    break;
                };
                let gives_check = position.gives_check(mv);
                before.push((position.board.clone(), position.state, position.side));
                position.make_move(mv);
                prop_assert_eq!(position.in_check(), gives_check);
                prop_assert_eq!(position.key().get(), position.compute_key());
            }
            while let Some((board, state, side)) = before.pop() {
                position.unmake_move();
                prop_assert_eq!(&position.board, &board);
                prop_assert_eq!(position.state, state);
                prop_assert_eq!(position.side, side);
            }
            prop_assert_eq!(position.history.len(), 0);
        }
    }
}
