//! Forsyth–Edwards Notation: [`Position::from_fen`], [`Position::to_fen`] and the starting
//! position. Parsing accepts only legal positions, so every `Position` satisfies the invariants
//! of the Position API.

use std::error::Error;
use std::fmt::{self, Write as _};

use super::{Position, RIGHTS};
use crate::bitboard::Bitboard;
use crate::board_state::BoardState;
use crate::types::{CastlingRights, Color, File, Piece, PieceKind, Rank, Side, Square};

/// The pieces of the first rank, from the a-file to the h-file.
const BACK_RANK: [PieceKind; 8] = [
    PieceKind::Rook,
    PieceKind::Knight,
    PieceKind::Bishop,
    PieceKind::Queen,
    PieceKind::King,
    PieceKind::Bishop,
    PieceKind::Knight,
    PieceKind::Rook,
];

/// Why a string is not the FEN of a legal position.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FenError {
    /// The string does not have six fields separated by spaces.
    FieldCount,
    /// The piece placement is malformed: not eight ranks of eight squares, or an unknown piece
    /// letter.
    Placement,
    /// The side to move is neither `w` nor `b`.
    SideToMove,
    /// The castling field is not `-` or distinct letters of `KQkq`, or names a right whose king or
    /// rook is not on its starting square.
    Castling,
    /// The en passant field is not `-` or a square behind a pawn that has just made a double step.
    EnPassant,
    /// The halfmove clock is not a number from 0 to 65535.
    HalfmoveClock,
    /// The fullmove number is not a number from 1 to 65535.
    FullmoveNumber,
    /// A side does not have exactly one king.
    Kings,
    /// A pawn stands on the first or the last rank.
    PawnOnBackRank,
    /// The side that is not to move is in check.
    OpponentInCheck,
}

impl fmt::Display for FenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::FieldCount => "FEN must have six fields separated by spaces",
            Self::Placement => "malformed piece placement",
            Self::SideToMove => "side to move must be `w` or `b`",
            Self::Castling => "invalid castling rights",
            Self::EnPassant => "invalid en passant square",
            Self::HalfmoveClock => "halfmove clock must be a number from 0 to 65535",
            Self::FullmoveNumber => "fullmove number must be a number from 1 to 65535",
            Self::Kings => "each side must have exactly one king",
            Self::PawnOnBackRank => "pawns cannot stand on the first or the last rank",
            Self::OpponentInCheck => "the side not to move is in check",
        };
        f.write_str(message)
    }
}

impl Error for FenError {}

impl Position {
    /// The starting position of a game, White to move.
    #[must_use]
    pub fn startpos() -> Self {
        let mut board = BoardState::empty();
        for (file, kind) in File::ALL.into_iter().zip(BACK_RANK) {
            let white = Piece::new(Color::White, kind);
            let black = Piece::new(Color::Black, kind);
            board.put(Square::from_coords(file, Rank::R1), white);
            board.put(
                Square::from_coords(file, Rank::R2),
                Piece::new(Color::White, PieceKind::Pawn),
            );
            board.put(
                Square::from_coords(file, Rank::R7),
                Piece::new(Color::Black, PieceKind::Pawn),
            );
            board.put(Square::from_coords(file, Rank::R8), black);
        }
        Self::from_parts(board, Color::White, CastlingRights::ALL, None, 0, 1)
    }

    /// Parses a position from FEN: placement, side to move, castling rights, en passant square,
    /// halfmove clock and fullmove number.
    ///
    /// An en passant square is kept only if a pawn can legally capture on it (ADR 0015), so
    /// [`Position::to_fen`] may print `-` where the input had a square.
    ///
    /// # Errors
    ///
    /// A [`FenError`] if the string is malformed or describes an illegal position: a side without
    /// exactly one king, a pawn on the first or last rank, castling rights without their king and
    /// rook, or the side not to move in check.
    pub fn from_fen(fen: &str) -> Result<Self, FenError> {
        let fields: Vec<&str> = fen.split_ascii_whitespace().collect();
        let &[placement, side, castling, en_passant, halfmove, fullmove] = fields.as_slice() else {
            return Err(FenError::FieldCount);
        };
        let board = parse_placement(placement)?;
        let side = match side {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return Err(FenError::SideToMove),
        };
        for color in [Color::White, Color::Black] {
            if board.pieces(color, PieceKind::King).count() != 1 {
                return Err(FenError::Kings);
            }
        }
        let back_ranks = Bitboard::rank(Rank::R1) | Bitboard::rank(Rank::R8);
        if !(board.of_kind(PieceKind::Pawn) & back_ranks).is_empty() {
            return Err(FenError::PawnOnBackRank);
        }
        let castling = parse_castling(castling, &board)?;
        let en_passant = parse_en_passant(en_passant, side, &board)?;
        let halfmove = halfmove
            .parse::<u16>()
            .map_err(|_| FenError::HalfmoveClock)?;
        let fullmove = fullmove
            .parse::<u16>()
            .ok()
            .filter(|&n| n >= 1)
            .ok_or(FenError::FullmoveNumber)?;
        let position = Self::from_parts(board, side, castling, en_passant, halfmove, fullmove);
        let them = !side;
        let king = position.king(them);
        if !(position.attackers(king, position.board.occupied()) & position.board.occupied_by(side))
            .is_empty()
        {
            return Err(FenError::OpponentInCheck);
        }
        debug_assert!(position.invariants_hold());
        Ok(position)
    }

    /// The position in FEN. Castling rights are written in the order `KQkq`, and the en passant
    /// square only when a capture on it is legal.
    #[must_use]
    pub fn to_fen(&self) -> String {
        let mut fen = String::with_capacity(90);
        for rank in Rank::ALL.into_iter().rev() {
            let mut empty = 0;
            for file in File::ALL {
                match self.board.piece_on(Square::from_coords(file, rank)) {
                    Some(piece) => {
                        if empty > 0 {
                            fen.push(char::from(b'0' + empty));
                            empty = 0;
                        }
                        fen.push(piece_letter(piece));
                    }
                    None => empty += 1,
                }
            }
            if empty > 0 {
                fen.push(char::from(b'0' + empty));
            }
            if rank != Rank::R1 {
                fen.push('/');
            }
        }
        fen.push_str(match self.side {
            Color::White => " w ",
            Color::Black => " b ",
        });
        let castling = self.state.castling;
        if castling == CastlingRights::NONE {
            fen.push('-');
        }
        for (color, side) in RIGHTS {
            if castling.has(color, side) {
                fen.push(castling_letter(color, side));
            }
        }
        match self.state.en_passant {
            Some(sq) => {
                let _ = write!(fen, " {sq}");
            }
            None => fen.push_str(" -"),
        }
        let _ = write!(fen, " {} {}", self.state.halfmove_clock, self.fullmove());
        fen
    }
}

/// The FEN letter of `piece`: uppercase for White, lowercase for Black.
fn piece_letter(piece: Piece) -> char {
    let letter = match piece.kind() {
        PieceKind::Pawn => 'p',
        PieceKind::Knight => 'n',
        PieceKind::Bishop => 'b',
        PieceKind::Rook => 'r',
        PieceKind::Queen => 'q',
        PieceKind::King => 'k',
    };
    match piece.color() {
        Color::White => letter.to_ascii_uppercase(),
        Color::Black => letter,
    }
}

/// The piece of the FEN letter `letter`, if it is one.
fn piece_from_letter(letter: char) -> Option<Piece> {
    let kind = match letter.to_ascii_lowercase() {
        'p' => PieceKind::Pawn,
        'n' => PieceKind::Knight,
        'b' => PieceKind::Bishop,
        'r' => PieceKind::Rook,
        'q' => PieceKind::Queen,
        'k' => PieceKind::King,
        _ => return None,
    };
    let color = if letter.is_ascii_uppercase() {
        Color::White
    } else {
        Color::Black
    };
    Some(Piece::new(color, kind))
}

/// The FEN letter of a castling right: `K`, `Q`, `k` or `q`.
const fn castling_letter(color: Color, side: Side) -> char {
    match (color, side) {
        (Color::White, Side::King) => 'K',
        (Color::White, Side::Queen) => 'Q',
        (Color::Black, Side::King) => 'k',
        (Color::Black, Side::Queen) => 'q',
    }
}

/// The squares of the king and the rook of a castling right before castling.
pub(super) const fn castling_squares(color: Color, side: Side) -> (Square, Square) {
    let rank = match color {
        Color::White => Rank::R1,
        Color::Black => Rank::R8,
    };
    let rook_file = match side {
        Side::King => File::H,
        Side::Queen => File::A,
    };
    (
        Square::from_coords(File::E, rank),
        Square::from_coords(rook_file, rank),
    )
}

/// Parses the piece placement: ranks 8 to 1 separated by `/`, each a run of piece letters and
/// digits for empty squares that covers exactly eight files.
fn parse_placement(placement: &str) -> Result<BoardState, FenError> {
    let mut board = BoardState::empty();
    let ranks: Vec<&str> = placement.split('/').collect();
    if ranks.len() != 8 {
        return Err(FenError::Placement);
    }
    for (rank, row) in Rank::ALL.into_iter().rev().zip(ranks) {
        let mut file = 0;
        for c in row.chars() {
            if let Some(skip) = c.to_digit(10).filter(|n| (1..=8).contains(n)) {
                file += skip;
            } else {
                let piece = piece_from_letter(c).ok_or(FenError::Placement)?;
                let sq = u8::try_from(file)
                    .ok()
                    .and_then(File::from_index)
                    .ok_or(FenError::Placement)?;
                board.put(Square::from_coords(sq, rank), piece);
                file += 1;
            }
            if file > 8 {
                return Err(FenError::Placement);
            }
        }
        if file != 8 {
            return Err(FenError::Placement);
        }
    }
    Ok(board)
}

/// Parses the castling field and checks that the king and rook of every right stand on their
/// starting squares.
fn parse_castling(field: &str, board: &BoardState) -> Result<CastlingRights, FenError> {
    if field == "-" {
        return Ok(CastlingRights::NONE);
    }
    let mut named = [false; 4];
    for c in field.chars() {
        let index = RIGHTS
            .iter()
            .position(|&(color, side)| castling_letter(color, side) == c)
            .ok_or(FenError::Castling)?;
        if named[index] {
            return Err(FenError::Castling);
        }
        named[index] = true;
    }
    let mut rights = CastlingRights::ALL;
    for (&(color, side), named) in RIGHTS.iter().zip(named) {
        let (king, rook) = castling_squares(color, side);
        if !named {
            rights.remove(color, side);
        } else if board.piece_on(king) != Some(Piece::new(color, PieceKind::King))
            || board.piece_on(rook) != Some(Piece::new(color, PieceKind::Rook))
        {
            return Err(FenError::Castling);
        }
    }
    Ok(rights)
}

/// Parses the en passant field: `-`, or the empty square a pawn of the side not to move has just
/// passed with a double step from an empty square. Whether a capture on it is legal is decided
/// later.
fn parse_en_passant(
    field: &str,
    side: Color,
    board: &BoardState,
) -> Result<Option<Square>, FenError> {
    if field == "-" {
        return Ok(None);
    }
    let mut chars = field.chars();
    let (Some(file), Some(rank), None) = (chars.next(), chars.next(), chars.next()) else {
        return Err(FenError::EnPassant);
    };
    let file = u8::try_from(u32::from(file).wrapping_sub(u32::from('a')))
        .ok()
        .and_then(File::from_index)
        .ok_or(FenError::EnPassant)?;
    // The rank letter of the square and the ranks of the square, the pawn and its origin.
    let (letter, target_rank, pawn_rank, origin_rank) = match side {
        Color::White => ('6', Rank::R6, Rank::R5, Rank::R7),
        Color::Black => ('3', Rank::R3, Rank::R4, Rank::R2),
    };
    let target = Square::from_coords(file, target_rank);
    let pawn = Square::from_coords(file, pawn_rank);
    let origin = Square::from_coords(file, origin_rank);
    if rank != letter
        || board.piece_on(pawn) != Some(Piece::new(!side, PieceKind::Pawn))
        || board.piece_on(target).is_some()
        || board.piece_on(origin).is_some()
    {
        return Err(FenError::EnPassant);
    }
    Ok(Some(target))
}

#[cfg(test)]
mod tests {
    //! FEN parsing, writing and the checks that reject illegal positions.

    use super::*;

    /// The FEN of the starting position.
    const STARTPOS_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    /// Kiwipete, a position with every kind of move.
    const KIWIPETE: &str = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";

    /// The starting position parses from its FEN and equals [`Position::startpos`].
    #[test]
    fn startpos_matches_its_fen() {
        let parsed = Position::from_fen(STARTPOS_FEN);
        assert_eq!(parsed, Ok(Position::startpos()));
        assert_eq!(Position::startpos().to_fen(), STARTPOS_FEN);
    }

    /// FEN strings of legal positions come back unchanged.
    #[test]
    fn fen_round_trips() {
        for fen in [
            STARTPOS_FEN,
            KIWIPETE,
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
            "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
            "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
            "rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3",
            "4k3/8/8/8/8/8/8/4K3 b - - 99 120",
        ] {
            let position = Position::from_fen(fen);
            assert_eq!(position.map(|p| p.to_fen()), Ok(fen.to_owned()), "{fen}");
        }
    }

    /// An en passant square is kept only when a capture on it is legal (ADR 0015).
    #[test]
    fn en_passant_square_needs_a_legal_capture() {
        // No black pawn next to the e4 pawn.
        let no_capturer = "4k3/8/8/8/4P3/8/8/4K3 b - e3 0 1";
        assert_eq!(
            Position::from_fen(no_capturer).map(|p| p.to_fen()),
            Ok("4k3/8/8/8/4P3/8/8/4K3 b - - 0 1".to_owned())
        );
        // The d4 pawn could capture, but the capture would expose its king on the fourth rank.
        let pinned = "8/8/8/8/k2pP2R/8/8/4K3 b - e3 0 1";
        assert_eq!(
            Position::from_fen(pinned).map(|p| p.to_fen()),
            Ok("8/8/8/8/k2pP2R/8/8/4K3 b - - 0 1".to_owned())
        );
        let legal = "4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 1";
        assert_eq!(
            Position::from_fen(legal).map(|p| p.to_fen()),
            Ok(legal.to_owned())
        );
    }

    /// Malformed fields and illegal positions are rejected with the matching error.
    #[test]
    fn rejects_bad_fen() {
        for (fen, error) in [
            ("", FenError::FieldCount),
            ("8/8/8/8/8/8/8/8 w - - 0", FenError::FieldCount),
            ("4k3/8/8/8/8/8/8/4K3 w - - 0 1 extra", FenError::FieldCount),
            ("4k3/8/8/8/8/8/4K3 w - - 0 1", FenError::Placement),
            ("4k3/9/8/8/8/8/8/4K3 w - - 0 1", FenError::Placement),
            ("4k3/8/8/8/8/8/8/4K4 w - - 0 1", FenError::Placement),
            ("4k3/8/8/8/8/8/8/4K2X w - - 0 1", FenError::Placement),
            ("4k3/8/8/8/8/8/8/4K3 x - - 0 1", FenError::SideToMove),
            ("4k3/8/8/8/8/8/8/4K3 w X - 0 1", FenError::Castling),
            ("4k3/8/8/8/8/8/8/4K3 w K - 0 1", FenError::Castling),
            ("r3k2r/8/8/8/8/8/8/R3K2R w KK - 0 1", FenError::Castling),
            ("4k3/8/8/8/8/8/8/4K3 w - e9 0 1", FenError::EnPassant),
            ("4k3/8/8/8/8/8/8/4K3 w - e6 0 1", FenError::EnPassant),
            ("4k3/8/8/8/8/8/8/4K3 w - - x 1", FenError::HalfmoveClock),
            ("4k3/8/8/8/8/8/8/4K3 w - - 0 0", FenError::FullmoveNumber),
            ("8/8/8/8/8/8/8/4K3 w - - 0 1", FenError::Kings),
            ("4k3/8/8/8/8/8/8/3KK3 w - - 0 1", FenError::Kings),
            ("4k2P/8/8/8/8/8/8/4K3 w - - 0 1", FenError::PawnOnBackRank),
            ("4k3/8/8/8/8/8/8/4R1K1 w - - 0 1", FenError::OpponentInCheck),
        ] {
            assert_eq!(Position::from_fen(fen), Err(error), "{fen}");
        }
    }

    /// Every error has a message.
    #[test]
    fn errors_display() {
        assert_eq!(
            FenError::Kings.to_string(),
            "each side must have exactly one king"
        );
    }
}
