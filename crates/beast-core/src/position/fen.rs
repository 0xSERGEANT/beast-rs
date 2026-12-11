//! Forsyth–Edwards Notation as section 16.1 of the PGN standard of 12 March 1994 defines it
//! (ADR 0027): [`Position::from_fen`], [`Position::to_fen`] and the starting position. Parsing
//! reads the six fields and then checks the rules of a valid position (ADR 0018), so every
//! `Position` satisfies the invariants of the Position API.

use std::error::Error;
use std::fmt::{self, Write as _};

use super::{Position, RIGHTS};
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

/// Why a string is not the FEN of a valid position: a malformed field, or a broken rule of
/// ADR 0018. The rules are reported in the order of the ADR, after every field has parsed.
///
/// The enum is exhaustive on purpose (ADR 0020): a new variant breaks the build of every `match`
/// that does not handle it, which inside the workspace lists every place to update.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FenError {
    /// The string is not six non-empty fields separated by single spaces.
    FieldCount,
    /// The piece placement is malformed: not eight ranks of eight squares, an unknown piece
    /// letter, or two digits in a row.
    Placement,
    /// The side to move is neither `w` nor `b`.
    SideToMove,
    /// The castling field is not `-` or letters of `KQkq` in this order, each at most once, or it
    /// names a right whose king or rook is not on its starting square.
    Castling,
    /// The en passant field is not `-` or a square behind a pawn that has just made a double step.
    EnPassant,
    /// The halfmove clock is not a number from 0 to 65535 written without a sign or leading zeros.
    HalfmoveClock,
    /// The fullmove number is not a number from 1 to 65535 written without a sign or leading
    /// zeros.
    FullmoveNumber,
    /// A side does not have exactly one king.
    Kings,
    /// A pawn stands on the first or the last rank.
    PawnOnBackRank,
    /// A side has more pawns and extra pieces than its eight pawns allow: queens beyond one,
    /// rooks and knights beyond two, and bishops beyond one on each square color each need a
    /// promotion.
    Material,
    /// The side that is not to move is in check.
    OpponentInCheck,
}

impl fmt::Display for FenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::FieldCount => "FEN must have six fields separated by single spaces",
            Self::Placement => "malformed piece placement",
            Self::SideToMove => "side to move must be `w` or `b`",
            Self::Castling => "invalid castling rights",
            Self::EnPassant => "invalid en passant square",
            Self::HalfmoveClock => "halfmove clock must be a number from 0 to 65535",
            Self::FullmoveNumber => "fullmove number must be a number from 1 to 65535",
            Self::Kings => "each side must have exactly one king",
            Self::PawnOnBackRank => "pawns cannot stand on the first or the last rank",
            Self::Material => "a side has more material than eight pawns and promotions allow",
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
        Self::assemble(board, Color::White, CastlingRights::ALL, None, 0, 1).completed()
    }

    /// Parses a position from FEN: placement, side to move, castling rights, en passant square,
    /// halfmove clock and fullmove number, as section 16.1 of the PGN standard of 12 March 1994
    /// defines them (ADR 0027).
    ///
    /// Only the form that [`Position::to_fen`] prints is accepted (ADR 0019): single spaces
    /// between the fields, no two digits in a row in the placement, castling letters in the
    /// order `KQkq`, and numbers without a sign or leading zeros. The one difference: an en
    /// passant square is kept only if a pawn can legally capture on it (ADR 0015), so `to_fen` may
    /// print `-` where the input had a square.
    ///
    /// # Errors
    ///
    /// A [`FenError`] if a field is malformed or the position breaks a rule of ADR 0018: a side
    /// without exactly one king, a pawn on the first or last rank, more material than promotions
    /// can give, the side not to move in check, castling rights without their king and rook, or an
    /// en passant square that no double step has just passed.
    pub fn from_fen(fen: &str) -> Result<Self, FenError> {
        let fields: Vec<&str> = fen.split(' ').collect();
        let &[placement, side, castling, en_passant, halfmove, fullmove] = fields.as_slice() else {
            return Err(FenError::FieldCount);
        };
        if fields.iter().any(|field| field.is_empty()) {
            return Err(FenError::FieldCount);
        }
        let board = parse_placement(placement)?;
        let side = match side {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return Err(FenError::SideToMove),
        };
        let castling = parse_castling(castling)?;
        let en_passant = parse_en_passant(en_passant)?;
        let halfmove = parse_counter(halfmove).ok_or(FenError::HalfmoveClock)?;
        let fullmove = parse_counter(fullmove)
            .filter(|&n| n >= 1)
            .ok_or(FenError::FullmoveNumber)?;
        let position = Self::assemble(board, side, castling, en_passant, halfmove, fullmove);
        position.check_rules()?;
        Ok(position.completed())
    }

    /// The position in FEN, as section 16.1 of the PGN standard of 12 March 1994 defines it
    /// (ADR 0027). Castling rights are written in the order `KQkq`, and the en passant square
    /// only when a capture on it is legal (ADR 0015).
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
        let mut after_digit = false;
        for c in row.chars() {
            if let Some(skip) = c.to_digit(10).filter(|n| (1..=8).contains(n)) {
                if after_digit {
                    return Err(FenError::Placement);
                }
                after_digit = true;
                file += skip;
            } else {
                after_digit = false;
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

/// Parses the castling field: `-`, or letters of `KQkq` in this order, each at most once
/// (ADR 0019). Whether the king and rook of each right stand in place is a rule of ADR 0018,
/// checked later.
fn parse_castling(field: &str) -> Result<CastlingRights, FenError> {
    if field == "-" {
        return Ok(CastlingRights::NONE);
    }
    // Each letter may appear once, in the order of `RIGHTS`, so the letters are taken off the
    // front of the field in that order and nothing may be left.
    let mut rest = field;
    let mut rights = CastlingRights::ALL;
    for (color, side) in RIGHTS {
        match rest.strip_prefix(castling_letter(color, side)) {
            Some(after) => rest = after,
            None => rights.remove(color, side),
        }
    }
    if rest.is_empty() {
        Ok(rights)
    } else {
        Err(FenError::Castling)
    }
}

/// Parses a move counter as `to_fen` writes it: decimal digits without a sign or leading zeros,
/// at most 65535.
fn parse_counter(field: &str) -> Option<u16> {
    let canonical =
        field.bytes().all(|b| b.is_ascii_digit()) && (field == "0" || !field.starts_with('0'));
    canonical.then(|| field.parse().ok()).flatten()
}

/// Parses the en passant field: `-` or a square name. Whether a double step has just passed the
/// square is a rule of ADR 0018, and whether a capture on it is legal decides whether it is kept
/// (ADR 0015); both are checked later.
fn parse_en_passant(field: &str) -> Result<Option<Square>, FenError> {
    if field == "-" {
        return Ok(None);
    }
    let mut chars = field.chars();
    let (Some(file), Some(rank), None) = (chars.next(), chars.next(), chars.next()) else {
        return Err(FenError::EnPassant);
    };
    let index =
        |c: char, first: char| u8::try_from(u32::from(c).wrapping_sub(u32::from(first))).ok();
    let file = index(file, 'a').and_then(File::from_index);
    let rank = index(rank, '1').and_then(Rank::from_index);
    match (file, rank) {
        (Some(file), Some(rank)) => Ok(Some(Square::from_coords(file, rank))),
        _ => Err(FenError::EnPassant),
    }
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

    /// The FEN of `fen` after the UCI move `uci`, which must be legal.
    fn fen_after(fen: &str, uci: &str) -> (Position, String) {
        let mut position = Position::from_fen(fen).unwrap_or_else(|err| panic!("{fen}: {err}"));
        let mv = position
            .parse_uci_move(uci)
            .unwrap_or_else(|err| panic!("{uci} in {fen}: {err}"));
        position.make_move(mv);
        let printed = position.to_fen();
        (position, printed)
    }

    /// After a move of Black from the largest fullmove number, the number saturates, and the
    /// printed FEN reads back as the same position.
    #[test]
    fn round_trip_after_the_largest_fullmove_number() {
        let (position, fen) = fen_after("4k3/8/8/8/8/8/8/4K3 b - - 0 65535", "e8d8");
        assert_eq!(fen, "3k4/8/8/8/8/8/8/4K3 w - - 1 65535");
        assert_eq!(Position::from_fen(&fen), Ok(position));
    }

    /// After a quiet move from the largest halfmove clock, the clock saturates, and the printed
    /// FEN reads back as the same position.
    #[test]
    fn round_trip_after_the_largest_halfmove_clock() {
        let (position, fen) = fen_after("4k3/8/8/8/8/8/8/4K3 w - - 65535 10", "e1d1");
        assert_eq!(fen, "4k3/8/8/8/8/8/8/3K4 b - - 65535 10");
        assert_eq!(Position::from_fen(&fen), Ok(position));
    }

    /// Fields are separated by exactly one space, with none before the first or after the last.
    #[test]
    fn fields_are_separated_by_single_spaces() {
        for fen in [
            "4k3/8/8/8/8/8/8/4K3  w - - 0 1",
            " 4k3/8/8/8/8/8/8/4K3 w - - 0 1",
            "4k3/8/8/8/8/8/8/4K3 w - - 0 1 ",
            "4k3/8/8/8/8/8/8/4K3\tw - - 0 1",
        ] {
            assert!(Position::from_fen(fen).is_err(), "{fen:?}");
        }
        assert_eq!(
            Position::from_fen("4k3/8/8/8/8/8/8/4K3  w - - 0 1"),
            Err(FenError::FieldCount)
        );
    }

    /// Empty squares of a rank are written as one digit, never two digits in a row.
    #[test]
    fn placement_has_no_adjacent_digits() {
        assert_eq!(
            Position::from_fen("4k3/44/8/8/8/8/8/4K3 w - - 0 1"),
            Err(FenError::Placement)
        );
        assert_eq!(
            Position::from_fen("4k3/8/8/8/8/8/8/4K12 w - - 0 1"),
            Err(FenError::Placement)
        );
    }

    /// Castling letters come in the order `KQkq`, each at most once.
    #[test]
    fn castling_letters_are_in_order() {
        for castling in ["QK", "kK", "qk", "KK", "KKq", "Kqk"] {
            let fen = format!("r3k2r/8/8/8/8/8/8/R3K2R w {castling} - 0 1");
            assert_eq!(Position::from_fen(&fen), Err(FenError::Castling), "{fen}");
        }
        let fen = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";
        assert_eq!(
            Position::from_fen(fen).map(|p| p.to_fen()),
            Ok(fen.to_owned())
        );
    }

    /// The counters are plain decimal numbers: no sign, no leading zeros.
    #[test]
    fn counters_have_no_sign_or_leading_zeros() {
        for halfmove in ["+3", "-0", "03", "00", " 3"] {
            let fen = format!("4k3/8/8/8/8/8/8/4K3 w - - {halfmove} 1");
            assert!(Position::from_fen(&fen).is_err(), "{fen:?}");
        }
        for (halfmove, fullmove) in [("+3", "1"), ("03", "1"), ("00", "1")] {
            let fen = format!("4k3/8/8/8/8/8/8/4K3 w - - {halfmove} {fullmove}");
            assert_eq!(
                Position::from_fen(&fen),
                Err(FenError::HalfmoveClock),
                "{fen}"
            );
        }
        for fullmove in ["+1", "01", "0", "65536"] {
            let fen = format!("4k3/8/8/8/8/8/8/4K3 w - - 0 {fullmove}");
            assert_eq!(
                Position::from_fen(&fen),
                Err(FenError::FullmoveNumber),
                "{fen}"
            );
        }
        assert!(Position::from_fen("4k3/8/8/8/8/8/8/4K3 w - - 0 65535").is_ok());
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
