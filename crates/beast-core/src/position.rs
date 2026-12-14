//! Layer 2: [`Position`], the only public access to the chess rules. It answers what stands on the
//! board, which moves are legal and how a move changes the position, always in layer 0 types:
//! bitboards stay inside `beast-core`.
//!
//! The submodules split the work: `fen` reads and writes FEN, `make` applies and takes back moves,
//! `movegen` generates legal moves by category, `see` evaluates exchanges, `notation` reads moves
//! in UCI and SAN notation, and `rules` holds the rules every position satisfies. The test-only
//! `differential` compares the whole API with the `shakmaty` crate.

#[cfg(test)]
mod differential;
mod fen;
mod make;
mod movegen;
mod notation;
mod rules;
mod see;

use std::fmt;

pub use fen::FenError;
pub use movegen::{All, Captures, Evasions, GenKind, Quiets};
pub use notation::MoveParseError;

use crate::attacks;
use crate::bitboard::Bitboard;
use crate::board_state::BoardState;
use crate::types::{
    CastlingRights, Color, Key, Move, Phase, Piece, PieceKind, Ply, Square, SquareSet,
};
use crate::zobrist;

/// The last change that led to a position, which decides what may take it back (ADR 0021).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum LastChange {
    /// The position was set up, by [`Position::startpos`], [`Position::from_fen`] or
    /// [`Position::mirrored`]; nothing can be taken back.
    Setup,
    /// A null move, taken back by [`Position::unmake_null`].
    Null,
    /// A move, taken back by [`Position::unmake_move`].
    Move {
        /// The move played.
        mv: Move,
        /// The piece it captured, if any.
        captured: Option<Piece>,
    },
}

/// One invariant of a single position, as [`Position::broken_invariant`] names the first one that
/// fails, in the order it checks them.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Invariant {
    /// The bitboards and the mailbox disagree.
    Board,
    /// The position breaks a rule of ADR 0018; the error names the rule.
    Rules(FenError),
    /// The en passant square allows no legal capture (ADR 0015).
    EnPassant,
    /// The stored key differs from the key computed from scratch.
    Key,
    /// The stored checkers differ from the checkers computed from scratch.
    Checkers,
}

/// What a position knows beyond the placement and the side to move: the part that `make_move`
/// cannot undo from the move alone, so every made move pushes the previous one on a stack
/// (ADR 0005).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct StateInfo {
    /// The Zobrist key of the position.
    key: u64,
    /// The castling rights still available.
    castling: CastlingRights,
    /// The square a pawn may capture en passant on; set only when such a capture is legal
    /// (ADR 0015).
    en_passant: Option<Square>,
    /// Plies since the last capture or pawn move, saturating at `u16::MAX` (ADR 0019).
    halfmove_clock: u16,
    /// The fullmove number: 1 at the start, increased after every move of Black, saturating at
    /// `u16::MAX` so that every position prints a FEN that reads back (ADR 0019).
    fullmove: u16,
    /// Plies since the last null move or since the start of the history.
    plies_from_null: u16,
    /// The enemy pieces giving check to the side to move.
    checkers: Bitboard,
    /// The change that led to this position.
    last_change: LastChange,
}

/// A chess position with the history of the moves made since it was set up.
///
/// Built with [`Position::startpos`] or [`Position::from_fen`] and changed only through
/// [`Position::make_move`] and its counterparts, so it always holds a legal position: each side
/// has one king, and the side that is not to move is not in check.
///
/// Two positions are equal when their placement, side to move, castling rights, en passant
/// square, halfmove clock and move number are equal; the history of moves is not compared, so
/// `Position::from_fen(&p.to_fen()) == Ok(p)`.
#[derive(Clone)]
pub struct Position {
    /// Where the pieces stand.
    board: BoardState,
    /// The side to move.
    side: Color,
    /// The state of the current position.
    state: StateInfo,
    /// The states of the earlier positions, oldest first; `make_move` pushes, `unmake_move` pops.
    history: Vec<StateInfo>,
}

impl Position {
    /// A position with an empty history whose key and checkers are not computed yet: the parts
    /// as given, for [`Position::check_rules`] and then [`Position::completed`].
    fn assemble(
        board: BoardState,
        side: Color,
        castling: CastlingRights,
        en_passant: Option<Square>,
        halfmove_clock: u16,
        fullmove: u16,
    ) -> Self {
        Self {
            board,
            side,
            state: StateInfo {
                key: 0,
                castling,
                en_passant,
                halfmove_clock,
                fullmove,
                plies_from_null: 0,
                checkers: Bitboard::EMPTY,
                last_change: LastChange::Setup,
            },
            history: Vec::new(),
        }
    }

    /// The assembled position of a valid placement with its derived state: the en passant
    /// square kept only if a pawn can legally capture on it (ADR 0015), and the key and checkers
    /// computed from scratch.
    fn completed(mut self) -> Self {
        self.state.en_passant = self
            .state
            .en_passant
            .filter(|&sq| self.en_passant_is_legal(sq));
        self.state.key = self.compute_key();
        self.state.checkers = self.compute_checkers();
        debug_assert_eq!(self.broken_invariant(), None, "{self:?} is not valid");
        self
    }

    /// The side to move.
    #[must_use]
    pub const fn side_to_move(&self) -> Color {
        self.side
    }

    /// The piece on `sq`, if any.
    #[must_use]
    pub const fn piece_on(&self, sq: Square) -> Option<Piece> {
        self.board.piece_on(sq)
    }

    /// The squares of the pieces of kind `k` that belong to `c`.
    #[must_use]
    pub fn pieces(&self, c: Color, k: PieceKind) -> SquareSet {
        self.board.pieces(c, k).to_square_set()
    }

    /// The squares of every piece of `c`.
    #[must_use]
    pub const fn occupied_by(&self, c: Color) -> SquareSet {
        self.board.occupied_by(c).to_square_set()
    }

    /// The square of the king of `c`.
    #[must_use]
    pub fn king_square(&self, c: Color) -> Square {
        self.king(c)
    }

    /// The king zone of `c`: the square of its king and every square that king attacks, nine
    /// squares in the middle of the board and fewer on an edge. The evaluation, the search and
    /// the arena all use this one zone (ADR 0030).
    #[must_use]
    pub fn king_zone(&self, c: Color) -> SquareSet {
        let king = self.king(c);
        (attacks::king_attacks(king) | Bitboard::from_square(king)).to_square_set()
    }

    /// The castling rights still available.
    #[must_use]
    pub const fn castling_rights(&self) -> CastlingRights {
        self.state.castling
    }

    /// The Zobrist key of the position: equal positions have equal keys. Opaque, for the
    /// transposition table and repetition detection only (ADR 0024).
    #[must_use]
    pub const fn key(&self) -> Key {
        Key::new(self.state.key)
    }

    /// The squares the piece on `sq` attacks, through the current occupancy; empty when `sq` is
    /// empty. A pawn attacks the two squares diagonally ahead, whether or not anything stands there.
    #[must_use]
    pub fn attacks_from(&self, sq: Square) -> SquareSet {
        self.board.piece_on(sq).map_or(SquareSet::EMPTY, |piece| {
            piece_attacks(piece, sq, self.board.occupied()).to_square_set()
        })
    }

    /// The squares that the piece moved by `mv` attacks from the destination of `mv` on the board
    /// after `mv`: the promoted piece for a promotion, the king for castling (ADR 0039). A slider
    /// attacks through the square it has left. Empty when no piece stands on the origin of `mv`.
    ///
    /// The search computes `MoveFacts::hits_king_zone` with it before it makes the move.
    #[must_use]
    pub fn attacks_after(&self, mv: Move) -> SquareSet {
        let Some(piece) = self.board.piece_on(mv.from()) else {
            return SquareSet::EMPTY;
        };
        let piece = mv
            .promotion()
            .map_or(piece, |kind| Piece::new(piece.color(), kind));
        // The square a piece stands on never blocks its own attacks, so only the origin it leaves
        // changes the occupancy that matters.
        let occupied = self.board.occupied() & !Bitboard::from_square(mv.from());
        piece_attacks(piece, mv.to(), occupied).to_square_set()
    }

    /// The pieces of `by` that attack `sq`.
    #[must_use]
    pub fn attackers_to(&self, sq: Square, by: Color) -> SquareSet {
        (self.attackers(sq, self.board.occupied()) & self.board.occupied_by(by)).to_square_set()
    }

    /// The enemy pieces that give check to the side to move.
    #[must_use]
    pub const fn checkers(&self) -> SquareSet {
        self.state.checkers.to_square_set()
    }

    /// The pieces of `c` pinned to their own king: each is the only piece between the king and
    /// an enemy bishop, rook or queen.
    #[must_use]
    pub fn pinned(&self, c: Color) -> SquareSet {
        (self.blockers(c) & self.board.occupied_by(c)).to_square_set()
    }

    /// Whether the side to move is in check.
    #[must_use]
    pub const fn in_check(&self) -> bool {
        !self.state.checkers.is_empty()
    }

    /// Whether the position repeats an earlier one, for scoring it as a draw (ADR 0016).
    ///
    /// `plies_from_root` is the distance from the root of the search. One earlier occurrence
    /// after the root is enough; occurrences at the root or before it, in the game history, count
    /// only when there are two of them. Only positions with the same side to move, after the last
    /// capture, pawn move or null move, are compared.
    #[must_use]
    pub fn is_repetition(&self, plies_from_root: Ply) -> bool {
        let window = usize::from(self.state.halfmove_clock.min(self.state.plies_from_null))
            .min(self.history.len());
        let in_tree = usize::from(plies_from_root.get());
        let mut before_root = 0;
        for distance in (4..=window).step_by(2) {
            if self.history[self.history.len() - distance].key == self.state.key {
                if distance < in_tree {
                    return true;
                }
                before_root += 1;
                if before_root == 2 {
                    return true;
                }
            }
        }
        false
    }

    /// Plies since the last capture or pawn move, for the fifty-move rule of Article 9.3 of the
    /// FIDE Laws of Chess in force from 1 January 2023 (ADR 0027).
    #[must_use]
    pub const fn halfmove_clock(&self) -> u16 {
        self.state.halfmove_clock
    }

    /// Whether neither side can ever checkmate: no pawns, rooks or queens, and either at most one
    /// knight or bishop in total, or only bishops, all on squares of one color. These are the
    /// dead positions of Article 5.2.2 of the FIDE Laws of Chess in force from 1 January 2023
    /// (ADR 0027) that the material alone decides; dead positions that depend on the placement,
    /// such as locked pawn chains, are not recognized.
    #[must_use]
    pub fn has_insufficient_material(&self) -> bool {
        let board = &self.board;
        let heavy = board.of_kind(PieceKind::Pawn)
            | board.of_kind(PieceKind::Rook)
            | board.of_kind(PieceKind::Queen);
        if !heavy.is_empty() {
            return false;
        }
        let knights = board.of_kind(PieceKind::Knight);
        let bishops = board.of_kind(PieceKind::Bishop);
        let on_dark = bishops & Bitboard::DARK_SQUARES;
        (knights | bishops).count() <= 1
            || (knights.is_empty() && (on_dark.is_empty() || on_dark == bishops))
    }

    /// The position seen from the other side: the board flipped vertically and the colors
    /// swapped, together with the side to move, castling rights and en passant square. The history
    /// is not carried over.
    #[must_use]
    pub fn mirrored(&self) -> Self {
        let mut board = BoardState::empty();
        for sq in squares() {
            if let Some(piece) = self.board.piece_on(sq) {
                board.put(sq.flip_vertical(), Piece::new(!piece.color(), piece.kind()));
            }
        }
        let mut castling = CastlingRights::ALL;
        for (color, side) in CastlingRights::EACH {
            if !self.state.castling.has(!color, side) {
                castling.remove(color, side);
            }
        }
        // The rules are symmetric under swapping the colors and flipping the board, so the mirror
        // of a valid position is valid.
        Self::assemble(
            board,
            !self.side,
            castling,
            self.state.en_passant.map(Square::flip_vertical),
            self.state.halfmove_clock,
            self.fullmove(),
        )
        .completed()
    }

    /// The game phase from the pieces left: knights and bishops weigh 1, rooks 2, queens 4, so
    /// the starting set is [`Phase::MIDGAME`] (24) and bare kings and pawns are
    /// [`Phase::ENDGAME`] (0). Extra pieces from promotion do not raise it above 24.
    #[must_use]
    pub fn game_phase(&self) -> Phase {
        let weight = |kind, weight| self.board.of_kind(kind).count() * weight;
        let total = weight(PieceKind::Knight, 1)
            + weight(PieceKind::Bishop, 1)
            + weight(PieceKind::Rook, 2)
            + weight(PieceKind::Queen, 4);
        u8::try_from(total)
            .ok()
            .and_then(Phase::new)
            .unwrap_or(Phase::MIDGAME)
    }

    /// The fullmove number: 1 at the start, increased after every Black move.
    const fn fullmove(&self) -> u16 {
        self.state.fullmove
    }

    /// The square of the king of `c`. A position always has one king per side; on a board without
    /// one this would return a1.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "trailing_zeros of a u64 is at most 64, and only the low six bits are used"
    )]
    fn king(&self, c: Color) -> Square {
        let kings = self.board.pieces(c, PieceKind::King);
        debug_assert_eq!(kings.count(), 1, "{c:?} must have one king");
        Square::from_low_bits(kings.0.trailing_zeros() as u8)
    }

    /// The pieces of both colors that attack `sq`, with sliders looking through `occupied`.
    fn attackers(&self, sq: Square, occupied: Bitboard) -> Bitboard {
        let board = &self.board;
        let bishops = board.of_kind(PieceKind::Bishop) | board.of_kind(PieceKind::Queen);
        let rooks = board.of_kind(PieceKind::Rook) | board.of_kind(PieceKind::Queen);
        (attacks::pawn_attacks(Color::White, sq) & board.pieces(Color::Black, PieceKind::Pawn))
            | (attacks::pawn_attacks(Color::Black, sq)
                & board.pieces(Color::White, PieceKind::Pawn))
            | (attacks::knight_attacks(sq) & board.of_kind(PieceKind::Knight))
            | (attacks::king_attacks(sq) & board.of_kind(PieceKind::King))
            | (attacks::bishop_attacks(sq, occupied) & bishops)
            | (attacks::rook_attacks(sq, occupied) & rooks)
    }

    /// The pieces of either color that stand alone between the king of `c` and an enemy slider
    /// aimed at it: moving such a piece off the line would expose the king.
    fn blockers(&self, c: Color) -> Bitboard {
        self.blockers_and_pinners(c).0
    }

    /// The blockers of the king of `c` (see [`Position::blockers`]) and the enemy sliders that
    /// pin a piece of `c` to it.
    fn blockers_and_pinners(&self, c: Color) -> (Bitboard, Bitboard) {
        let king = self.king(c);
        let them = !c;
        let board = &self.board;
        let queens = board.pieces(them, PieceKind::Queen);
        let mut snipers = (attacks::bishop_attacks(king, Bitboard::EMPTY)
            & (board.pieces(them, PieceKind::Bishop) | queens))
            | (attacks::rook_attacks(king, Bitboard::EMPTY)
                & (board.pieces(them, PieceKind::Rook) | queens));
        let occupied = board.occupied();
        let (mut blockers, mut pinners) = (Bitboard::EMPTY, Bitboard::EMPTY);
        while let Some(sniper) = snipers.pop_lsb() {
            let between = Bitboard::between(king, sniper) & occupied;
            if between.count() == 1 {
                blockers |= between;
                if !(between & board.occupied_by(c)).is_empty() {
                    pinners |= Bitboard::from_square(sniper);
                }
            }
        }
        (blockers, pinners)
    }

    /// Whether a pawn of the side to move can legally capture en passant on `target`: a pawn
    /// stands diagonally behind it, and after the capture its own king is not attacked.
    fn en_passant_is_legal(&self, target: Square) -> bool {
        let us = self.side;
        let mut capturers =
            attacks::pawn_attacks(!us, target) & self.board.pieces(us, PieceKind::Pawn);
        while let Some(from) = capturers.pop_lsb() {
            if self.en_passant_capture_is_safe(from, target) {
                return true;
            }
        }
        false
    }

    /// Whether the side to move keeps its king safe when its pawn on `from` captures en passant on
    /// `target`. The captured pawn and the capturer both leave their squares, which can open a
    /// line to the king, so the whole attack set is recomputed.
    fn en_passant_capture_is_safe(&self, from: Square, target: Square) -> bool {
        let us = self.side;
        let captured = Square::from_coords(target.file(), from.rank());
        let occupied =
            (self.board.occupied() ^ Bitboard::from_square(from) ^ Bitboard::from_square(captured))
                | Bitboard::from_square(target);
        let enemies = self.board.occupied_by(!us) ^ Bitboard::from_square(captured);
        (self.attackers(self.king(us), occupied) & enemies).is_empty()
    }

    /// The Zobrist key computed from scratch.
    fn compute_key(&self) -> u64 {
        let mut key = zobrist::castling(self.state.castling);
        for sq in squares() {
            if let Some(piece) = self.board.piece_on(sq) {
                key ^= zobrist::piece(piece, sq);
            }
        }
        if let Some(sq) = self.state.en_passant {
            key ^= zobrist::en_passant(sq.file());
        }
        if self.side == Color::Black {
            key ^= zobrist::side();
        }
        key
    }

    /// The enemy pieces attacking the king of the side to move, computed from scratch.
    fn compute_checkers(&self) -> Bitboard {
        self.attackers(self.king(self.side), self.board.occupied())
            & self.board.occupied_by(!self.side)
    }

    /// The first invariant of section 7 of the design doc that the position breaks, or `None`:
    /// the bitboards agree with the mailbox, the position satisfies the rules of ADR 0018, a
    /// stored en passant square allows a legal capture (ADR 0015), and the stored key and
    /// checkers equal the ones computed from scratch. Checked with `debug_assert_eq!` after every
    /// change.
    ///
    /// The order matters: the rules come first and check that each side has one king, which the
    /// later checks assume.
    fn broken_invariant(&self) -> Option<Invariant> {
        if !self.board.is_consistent() {
            return Some(Invariant::Board);
        }
        if let Err(rule) = self.check_rules() {
            return Some(Invariant::Rules(rule));
        }
        if self
            .state
            .en_passant
            .is_some_and(|sq| !self.en_passant_is_legal(sq))
        {
            return Some(Invariant::EnPassant);
        }
        if self.state.key != self.compute_key() {
            return Some(Invariant::Key);
        }
        if self.state.checkers != self.compute_checkers() {
            return Some(Invariant::Checkers);
        }
        None
    }

    /// Every field of the position, the history included, for tests that check that a change was
    /// taken back exactly. The pattern names each field without `..`, so a field added later does
    /// not compile until it is part of the snapshot.
    #[cfg(test)]
    fn snapshot(&self) -> (BoardState, Color, StateInfo, Vec<StateInfo>) {
        let Self {
            board,
            side,
            state,
            history,
        } = self;
        (board.clone(), *side, *state, history.clone())
    }
}

/// Positions compare by everything FEN records; the history is left out.
impl PartialEq for Position {
    fn eq(&self, other: &Self) -> bool {
        self.board == other.board
            && self.side == other.side
            && self.state.fullmove == other.state.fullmove
            && self.state.key == other.state.key
            && self.state.castling == other.state.castling
            && self.state.en_passant == other.state.en_passant
            && self.state.halfmove_clock == other.state.halfmove_clock
    }
}

impl Eq for Position {}

/// Shows the position as its FEN: `Position("rnbqkbnr/... w KQkq - 0 1")`.
impl fmt::Debug for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Position").field(&self.to_fen()).finish()
    }
}

/// The squares attacked by `piece` standing on `sq`, with sliders stopped by `occupied`.
fn piece_attacks(piece: Piece, sq: Square, occupied: Bitboard) -> Bitboard {
    match piece.kind() {
        PieceKind::Pawn => attacks::pawn_attacks(piece.color(), sq),
        PieceKind::Knight => attacks::knight_attacks(sq),
        PieceKind::Bishop => attacks::bishop_attacks(sq, occupied),
        PieceKind::Rook => attacks::rook_attacks(sq, occupied),
        PieceKind::Queen => attacks::queen_attacks(sq, occupied),
        PieceKind::King => attacks::king_attacks(sq),
    }
}

/// Every square of the board, a1 to h8.
fn squares() -> impl Iterator<Item = Square> {
    (0..64).filter_map(Square::from_index)
}

#[cfg(test)]
mod tests {
    //! Board queries, attack queries, the draw rules, mirroring and the game phase.

    use proptest::prelude::*;

    use super::*;
    use crate::testing::{KIWIPETE, ply, position, sq};
    use crate::types::MoveList;

    /// The set of the named squares.
    fn set(names: &[&str]) -> SquareSet {
        names.iter().fold(SquareSet::EMPTY, |set, name| {
            set | SquareSet::from_bits(1 << sq(name).index())
        })
    }

    /// Plays the moves named like `g1f3`, none of them special.
    fn play(position: &mut Position, moves: &[&str]) {
        for uci in moves {
            position.make_move(Move::new(sq(&uci[..2]), sq(&uci[2..])));
        }
    }

    /// A slider attacks through the square it has left, a promotion attacks as the promoted
    /// piece, castling as the king on its new square, and an empty origin attacks nothing.
    #[test]
    fn attacks_after_moves() {
        let rook = position("4k3/8/8/8/R7/8/8/4K3 w - - 0 1");
        let down = Move::new(sq("a4"), sq("a2"));
        assert_eq!(
            rook.attacks_after(down),
            set(&[
                "a1", "a3", "a4", "a5", "a6", "a7", "a8", "b2", "c2", "d2", "e2", "f2", "g2", "h2"
            ])
        );
        let pawn = position("4k3/1P6/8/8/8/8/8/4K3 w - - 0 1");
        let knight = Move::new_promotion(sq("b7"), sq("b8"), PieceKind::Knight);
        let knight = knight.unwrap_or_else(|| panic!("a knight promotion"));
        assert_eq!(pawn.attacks_after(knight), set(&["a6", "c6", "d7"]));
        let castle = position("4k3/8/8/8/8/8/8/4K2R w K - 0 1");
        let short = Move::new_castling(sq("e1"), sq("g1"));
        assert_eq!(
            castle.attacks_after(short),
            set(&["f1", "h1", "f2", "g2", "h2"])
        );
        assert_eq!(
            rook.attacks_after(Move::new(sq("b4"), sq("b5"))),
            SquareSet::EMPTY
        );
    }

    /// The king zone is the king square and its neighbors: nine squares in the middle, six on an
    /// edge, four in a corner, and the mirrored zone in the mirrored position.
    #[test]
    fn king_zones() {
        let middle = position("4k3/8/8/8/4K3/8/8/8 w - - 0 1");
        assert_eq!(
            middle.king_zone(Color::White),
            set(&["d3", "e3", "f3", "d4", "e4", "f4", "d5", "e5", "f5"])
        );
        assert_eq!(
            middle.king_zone(Color::Black),
            set(&["d7", "e7", "f7", "d8", "e8", "f8"])
        );
        let corner = position("7k/8/8/8/8/8/8/K7 w - - 0 1");
        assert_eq!(
            corner.king_zone(Color::White),
            set(&["a1", "b1", "a2", "b2"])
        );
        for position in [middle, corner, Position::startpos()] {
            let mirrored = position.mirrored();
            for color in [Color::White, Color::Black] {
                let flipped = position
                    .king_zone(color)
                    .iter()
                    .fold(SquareSet::EMPTY, |set, sq| {
                        set | SquareSet::from_bits(1 << sq.flip_vertical().index())
                    });
                assert_eq!(mirrored.king_zone(!color), flipped, "{position:?}");
            }
        }
    }

    /// The starting position answers the board queries.
    #[test]
    fn board_queries() {
        let start = Position::startpos();
        assert_eq!(start.side_to_move(), Color::White);
        assert_eq!(
            start.piece_on(sq("d8")),
            Some(Piece::new(Color::Black, PieceKind::Queen))
        );
        assert_eq!(start.piece_on(sq("e4")), None);
        assert_eq!(
            start.pieces(Color::White, PieceKind::Knight),
            set(&["b1", "g1"])
        );
        assert_eq!(start.occupied_by(Color::Black).len(), 16);
        assert_eq!(start.king_square(Color::Black), sq("e8"));
        assert_eq!(start.castling_rights(), CastlingRights::ALL);
        assert_eq!(start.halfmove_clock(), 0);
        assert!(!start.in_check());
    }

    /// Attacks follow the occupancy, and attackers are filtered by color.
    #[test]
    fn attack_queries() {
        let position = position("4k3/8/8/3q4/8/2N5/3P4/4K2R w K - 0 1");
        assert_eq!(position.attacks_from(sq("c3")).len(), 8);
        assert_eq!(position.attacks_from(sq("d2")), set(&["c3", "e3"]));
        assert_eq!(position.attacks_from(sq("e4")), SquareSet::EMPTY);
        // The queen on d5 sees up to d2 and stops there.
        assert!(position.attacks_from(sq("d5")).contains(sq("d2")));
        assert!(!position.attacks_from(sq("d5")).contains(sq("d1")));
        assert_eq!(position.attackers_to(sq("e3"), Color::White), set(&["d2"]));
        assert_eq!(position.attackers_to(sq("b5"), Color::White), set(&["c3"]));
        assert_eq!(position.attackers_to(sq("b5"), Color::Black), set(&["d5"]));
    }

    /// A piece alone between its king and an enemy slider is pinned; two pieces on the line are
    /// not; a check is recorded in `checkers`.
    #[test]
    fn pins_and_checks() {
        let pinned = position("4k3/8/8/8/1b5q/8/3P1P2/4K3 w - - 0 1");
        assert_eq!(pinned.pinned(Color::White), set(&["d2", "f2"]));
        assert_eq!(pinned.pinned(Color::Black), SquareSet::EMPTY);
        assert!(!pinned.in_check());
        let doubled = position("4k3/8/8/8/1b6/2P5/3P4/4K3 w - - 0 1");
        assert_eq!(doubled.pinned(Color::White), SquareSet::EMPTY);
        let check = position("4k3/8/8/8/1b6/8/8/4K2r w - - 0 1");
        assert!(check.in_check());
        assert_eq!(check.checkers(), set(&["b4", "h1"]));
    }

    /// `key` returns the bits the position keeps; equal positions, and the same placement reached
    /// by another order of moves, give equal keys, and a different position a different key
    /// (ADR 0024).
    #[test]
    fn keys() {
        let start = Position::startpos();
        assert_eq!(start.key().get(), start.state.key);
        assert_eq!(start.key().get(), start.compute_key());
        assert_eq!(position(&start.to_fen()).key(), start.key());

        let mut shuffled = Position::startpos();
        play(&mut shuffled, &["g1f3", "g8f6", "f3g1", "f6g8"]);
        assert_eq!(shuffled.key(), start.key());
        play(&mut shuffled, &["e2e4"]);
        assert_ne!(shuffled.key(), start.key());
    }

    /// A repetition in the tree counts the first time, one before the root only the second time
    /// (ADR 0016).
    #[test]
    fn repetitions() {
        let shuffle = ["g1f3", "g8f6", "f3g1", "f6g8"];
        let mut position = Position::startpos();
        play(&mut position, &shuffle);
        // The earlier occurrence is 4 plies back: inside a tree 5 plies deep, at the root of a
        // tree 4 plies deep.
        assert!(position.is_repetition(ply(5)));
        assert!(!position.is_repetition(ply(4)));
        assert!(!position.is_repetition(ply(0)));
        play(&mut position, &shuffle);
        assert!(position.is_repetition(ply(0)));
    }

    /// A null move cuts the search for repetitions: positions before it do not count.
    #[test]
    fn repetitions_stop_at_null_moves() {
        let mut position = Position::startpos();
        play(&mut position, &["g1f3"]);
        position.make_null();
        play(&mut position, &["f3g1"]);
        position.make_null();
        assert_eq!(position.board, Position::startpos().board);
        assert_eq!(position.side_to_move(), Color::White);
        assert!(!position.is_repetition(ply(20)));
    }

    /// What decides whether two positions repeat: the placement, the side to move, the castling
    /// rights and the en passant square, the first four fields of the FEN.
    fn repetition_fields(position: &Position) -> String {
        let fen = position.to_fen();
        fen.split(' ').take(4).collect::<Vec<_>>().join(" ")
    }

    /// The distances in plies back to every earlier position equal to the current one, found by
    /// taking back each move of a copy and comparing the FEN fields, with no bound from the
    /// halfmove clock: the search stops only at the setup or at a null move, before which
    /// nothing counts (ADR 0016).
    fn earlier_occurrences(position: &Position) -> Vec<usize> {
        let current = repetition_fields(position);
        let mut earlier = position.clone();
        let mut found = Vec::new();
        let mut distance = 0;
        while matches!(earlier.state.last_change, LastChange::Move { .. }) {
            earlier.unmake_move();
            distance += 1;
            if repetition_fields(&earlier) == current {
                found.push(distance);
            }
        }
        found
    }

    /// The rule of ADR 0016 applied to the earlier occurrences: one closer than the root is
    /// enough, otherwise two are needed.
    fn repeats(occurrences: &[usize], plies_from_root: usize) -> bool {
        occurrences
            .iter()
            .any(|&distance| distance < plies_from_root)
            || occurrences.len() >= 2
    }

    /// Starting positions for random games that repeat often: few pieces, and pawns whose moves
    /// and captures reset the halfmove clock.
    const REPEATING_GAMES: [&str; 4] = [
        "1n2k3/8/8/8/8/8/8/1N2K3 w - - 0 1",
        "4k2r/8/8/8/8/8/8/R3K3 w - - 0 1",
        "4k3/2p5/1n6/3P4/8/2N5/8/4K3 w - - 0 1",
        "r3k3/8/8/8/8/8/8/4K2R w Kq - 0 1",
    ];

    /// A position for the equality tests: every FEN field can change on its own.
    const EQUALITY_BASE: &str = "r3k2r/8/8/3pP3/8/8/8/R3K2R w KQkq - 3 20";

    /// Two positions that differ in one FEN field are not equal, and a position equals itself
    /// read again from its FEN.
    #[test]
    fn equality_compares_every_fen_field() {
        let base = position(EQUALITY_BASE);
        assert_eq!(base, position(EQUALITY_BASE));
        for (field, fen) in [
            ("placement", "r3k2r/8/8/3pP3/8/8/P7/R3K2R w KQkq - 3 20"),
            ("side", "r3k2r/8/8/3pP3/8/8/8/R3K2R b KQkq - 3 20"),
            ("castling", "r3k2r/8/8/3pP3/8/8/8/R3K2R w Kkq - 3 20"),
            ("en passant", "r3k2r/8/8/3pP3/8/8/8/R3K2R w KQkq d6 3 20"),
            ("halfmove clock", "r3k2r/8/8/3pP3/8/8/8/R3K2R w KQkq - 4 20"),
            (
                "fullmove number",
                "r3k2r/8/8/3pP3/8/8/8/R3K2R w KQkq - 3 21",
            ),
        ] {
            assert_ne!(base, position(fen), "{field}");
        }
    }

    /// Equality leaves out the history: a position reached by a move or a null move equals the
    /// same position read from its FEN.
    #[test]
    fn equality_ignores_the_history() {
        let mut played = Position::startpos();
        play(&mut played, &["e2e4"]);
        assert_eq!(played, position(&played.to_fen()));
        played.make_null();
        assert_eq!(played, position(&played.to_fen()));
    }

    /// Valid positions break no invariant.
    #[test]
    fn valid_positions_keep_every_invariant() {
        for position in [Position::startpos(), position(KIWIPETE)] {
            assert_eq!(position.broken_invariant(), None, "{position:?}");
        }
    }

    /// A mailbox that disagrees with the bitboards breaks the board invariant.
    #[test]
    fn invariant_board() {
        let mut broken = Position::startpos();
        broken
            .board
            .overwrite_mailbox(sq("e4"), Some(Piece::WhiteQueen));
        assert_eq!(broken.broken_invariant(), Some(Invariant::Board));
    }

    /// A second king breaks the king rule, and the check stops there instead of looking for the
    /// king of the side to move.
    #[test]
    fn invariant_rules_with_two_kings() {
        let mut broken = Position::startpos();
        broken.board.put(sq("e4"), Piece::WhiteKing);
        assert_eq!(
            broken.broken_invariant(),
            Some(Invariant::Rules(FenError::Kings))
        );
    }

    /// A castling right without its rook breaks the castling rule.
    #[test]
    fn invariant_rules_with_a_missing_rook() {
        let mut broken = Position::startpos();
        assert!(broken.board.remove(sq("h1")).is_some());
        assert_eq!(
            broken.broken_invariant(),
            Some(Invariant::Rules(FenError::Castling))
        );
    }

    /// An en passant square after a double step that no pawn can capture on breaks the en passant
    /// invariant, although the double step itself is possible.
    #[test]
    fn invariant_en_passant() {
        let mut broken = position("4k3/8/8/8/4P3/8/8/4K3 b - - 0 1");
        broken.state.en_passant = Some(sq("e3"));
        assert_eq!(broken.check_rules(), Ok(()));
        assert_eq!(broken.broken_invariant(), Some(Invariant::EnPassant));
    }

    /// A stored key that differs from the key computed from scratch breaks the key invariant.
    #[test]
    fn invariant_key() {
        let mut broken = Position::startpos();
        broken.state.key ^= 1;
        assert_eq!(broken.broken_invariant(), Some(Invariant::Key));
    }

    /// Stored checkers that differ from the ones computed from scratch break the checkers
    /// invariant.
    #[test]
    fn invariant_checkers() {
        let mut broken = Position::startpos();
        broken.state.checkers = Bitboard::from_square(sq("e8"));
        assert_eq!(broken.broken_invariant(), Some(Invariant::Checkers));
    }

    /// The castling letters of the four bits of `bits`, in FEN order, or `-`.
    fn castling_field(bits: u16) -> String {
        let letters: String = "KQkq"
            .chars()
            .enumerate()
            .filter(|&(bit, _)| bits >> bit & 1 != 0)
            .map(|(_, letter)| letter)
            .collect();
        if letters.is_empty() {
            "-".to_owned()
        } else {
            letters
        }
    }

    /// The FEN of `position` with field `field` replaced by a value chosen by `value`: a piece
    /// taken off the board, the other side, other castling rights, another en passant square, or
    /// other counters.
    fn with_one_field_changed(position: &Position, field: usize, value: u16) -> String {
        if field == 0 {
            let mut changed = position.clone();
            let square = Square::from_low_bits((value % 64).try_into().unwrap_or_default());
            if changed
                .board
                .piece_on(square)
                .is_some_and(|p| p.kind() != PieceKind::King)
            {
                changed.board.remove(square);
            }
            return changed.to_fen();
        }
        let fen = position.to_fen();
        let mut fields: Vec<String> = fen.split(' ').map(str::to_owned).collect();
        fields[field] = match field {
            1 if fields[1] == "w" => "b".to_owned(),
            1 => "w".to_owned(),
            2 => castling_field(value),
            3 if value % 9 == 8 => "-".to_owned(),
            3 => {
                let file = "abcdefgh"
                    .chars()
                    .nth(usize::from(value % 8))
                    .unwrap_or('a');
                let rank = if value.is_multiple_of(2) { 3 } else { 6 };
                format!("{file}{rank}")
            }
            _ => value.to_string(),
        };
        fields.join(" ")
    }

    proptest! {
        #![proptest_config(crate::test_support::config())]

        /// For every legal move of random positions, the attacks after the move are the attacks
        /// from its destination once the move is made (ADR 0039).
        #[test]
        fn attacks_after_match_the_made_move(mut pos in crate::test_support::positions()) {
            let mut moves = MoveList::new();
            pos.generate::<All>(&mut moves);
            for mv in moves.iter() {
                let predicted = pos.attacks_after(mv);
                pos.make_move(mv);
                let actual = pos.attacks_from(mv.to());
                pos.unmake_move();
                prop_assert_eq!(predicted, actual, "{} in {:?}", mv.to_uci(), pos);
            }
        }
    }

    proptest! {
        #![proptest_config(crate::test_support::config())]

        /// Equality is FEN equality: along random games, a position equals itself read from its
        /// FEN, and a copy with one FEN field changed is equal exactly when its FEN is.
        #[test]
        fn equal_exactly_when_the_fen_is_equal(
            kiwipete: bool,
            choices in prop::collection::vec(any::<usize>(), 0..30),
            field in 0_usize..6,
            value: u16,
        ) {
            let mut played = if kiwipete { position(KIWIPETE) } else { Position::startpos() };
            for choice in choices {
                let mut moves = MoveList::new();
                played.generate::<crate::position::All>(&mut moves);
                let Some(mv) = moves.iter().nth(choice % moves.len().max(1)) else {
                    break;
                };
                played.make_move(mv);
            }
            prop_assert_eq!(&position(&played.to_fen()), &played);
            if let Ok(changed) = Position::from_fen(&with_one_field_changed(&played, field, value)) {
                prop_assert_eq!(changed == played, changed.to_fen() == played.to_fen(), "{:?}", changed);
            }
        }
    }

    proptest! {
        #![proptest_config(crate::test_support::config())]

        /// Along random games with null moves, `is_repetition` agrees with a search through the
        /// whole history back to the last null move, for every distance from the root: the
        /// halfmove clock bound is only an optimization (ADR 0016). Four plies in ten take back
        /// the side's own previous move by playing it in reverse, so positions repeat often.
        #[test]
        fn repetition_window_is_only_an_optimization(
            start in 0..REPEATING_GAMES.len(),
            plies in prop::collection::vec((any::<usize>(), 0_u8..10), 0..60),
        ) {
            let mut position = position(REPEATING_GAMES[start]);
            // The moves played, `None` for a null move.
            let mut played: Vec<Option<Move>> = Vec::new();
            for (choice, kind) in plies {
                let occurrences = earlier_occurrences(&position);
                for plies_from_root in 0..=position.history.len() + 1 {
                    let root = Ply::new(u16::try_from(plies_from_root).unwrap_or(u16::MAX))
                        .unwrap_or(Ply::MAX);
                    prop_assert_eq!(
                        position.is_repetition(root),
                        repeats(&occurrences, plies_from_root),
                        "{} plies from the root in {:?}, earlier at {:?}",
                        plies_from_root, position, occurrences
                    );
                }
                if kind == 0 && !position.in_check() {
                    position.make_null();
                    played.push(None);
                    continue;
                }
                let back = played
                    .len()
                    .checked_sub(2)
                    .and_then(|index| played[index])
                    .map(|mv| Move::new(mv.to(), mv.from()))
                    .filter(|&mv| kind < 5 && position.is_legal(mv));
                let mut moves = MoveList::new();
                position.generate::<All>(&mut moves);
                let Some(mv) = back.or_else(|| moves.iter().nth(choice % moves.len().max(1))) else {
                    break;
                };
                position.make_move(mv);
                played.push(Some(mv));
            }
        }
    }

    /// Bare kings, a single minor piece and same-colored bishops cannot mate; anything else can.
    #[test]
    fn insufficient_material() {
        for (fen, insufficient) in [
            ("4k3/8/8/8/8/8/8/4K3 w - - 0 1", true),
            ("4k3/8/8/8/8/8/8/4KN2 w - - 0 1", true),
            ("4k3/8/8/8/8/8/8/2B1K3 w - - 0 1", true),
            ("4kb2/8/8/8/8/8/8/2B1K3 w - - 0 1", true),
            ("4k1b1/8/8/8/8/8/8/2B1K3 w - - 0 1", false),
            ("4k3/8/8/8/8/8/8/3NKN2 w - - 0 1", false),
            ("4kn2/8/8/8/8/8/8/2B1K3 w - - 0 1", false),
            ("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1", false),
            ("4k3/8/8/8/8/8/8/R3K3 w - - 0 1", false),
        ] {
            assert_eq!(
                position(fen).has_insufficient_material(),
                insufficient,
                "{fen}"
            );
        }
    }

    /// The phase counts minor pieces as 1, rooks as 2 and queens as 4, capped at 24.
    #[test]
    fn game_phase() {
        assert_eq!(Position::startpos().game_phase(), Phase::MIDGAME);
        assert_eq!(
            position("4k3/8/8/8/8/8/8/4K3 w - - 0 1").game_phase(),
            Phase::ENDGAME
        );
        assert_eq!(
            position("3qk3/8/8/8/8/8/8/R2QK3 w - - 0 1")
                .game_phase()
                .value(),
            10
        );
        assert_eq!(
            position("4k3/8/8/8/8/8/8/R3K2R w - - 0 1")
                .game_phase()
                .value(),
            4
        );
        assert_eq!(
            position("4k3/8/8/8/8/8/8/1N2KB2 w - - 0 1")
                .game_phase()
                .value(),
            2
        );
        let promoted = "QQQQkQQQ/8/8/8/8/8/8/4K3 b - - 0 1";
        assert_eq!(position(promoted).game_phase(), Phase::MIDGAME);
    }

    /// Mirroring flips the board, swaps the colors and the rights, and twice gives the position
    /// back.
    #[test]
    fn mirroring() {
        let fen = "rnbqkbnr/1pp1pppp/p7/3pP3/8/8/PPPP1PPP/RNB1KBNR w Qkq d6 0 3";
        let original = position(fen);
        let mirrored = original.mirrored();
        assert_eq!(
            mirrored.to_fen(),
            "rnb1kbnr/pppp1ppp/8/8/3Pp3/P7/1PP1PPPP/RNBQKBNR b KQq d3 0 3"
        );
        assert_eq!(mirrored.mirrored(), original);
        assert_eq!(
            Position::startpos().mirrored().to_fen(),
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQkq - 0 1"
        );
    }

    /// Equality ignores the history, and Debug shows the FEN.
    #[test]
    fn equality_and_debug() {
        let mut played = Position::startpos();
        play(&mut played, &["g1f3", "g8f6", "f3g1", "f6g8"]);
        let fresh = position("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 4 3");
        assert_eq!(played, fresh);
        assert_ne!(played, Position::startpos());
        assert_eq!(
            format!("{:?}", Position::startpos()),
            "Position(\"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1\")"
        );
    }
}
