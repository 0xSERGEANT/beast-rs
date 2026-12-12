//! Reading moves in text: [`Position::parse_uci_move`] for the long algebraic notation of the UCI
//! description of April 2006 (`e2e4`, `e7e8q`) and [`Position::parse_san`] for Standard Algebraic
//! Notation as section 8.2.3 of the PGN standard of 12 March 1994 defines it (`Nf3`, `exd5`,
//! `O-O`, `e8=Q+`), the editions of ADR 0027. Both return only legal moves of the position.

use std::error::Error;
use std::fmt;

use super::{All, Position};
use crate::types::{File, Move, MoveKind, MoveList, Piece, PieceKind, Rank, Square};

/// Why a string is not a legal move of the position.
///
/// The enum is exhaustive on purpose (ADR 0020): a new variant breaks the build of every `match`
/// that does not handle it, which inside the workspace lists every place to update.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MoveParseError {
    /// The string is not a move in the expected notation.
    Syntax,
    /// The notation is well formed, but no legal move matches it.
    Illegal,
    /// The SAN move matches more than one legal move: the origin is not disambiguated.
    Ambiguous,
}

impl fmt::Display for MoveParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Syntax => "malformed move",
            Self::Illegal => "illegal move",
            Self::Ambiguous => "ambiguous move",
        })
    }
}

impl Error for MoveParseError {}

/// The annotations SAN may end with, longest first so that `!!` is not read as `!`.
const ANNOTATIONS: [&str; 6] = ["!!", "??", "!?", "?!", "!", "?"];

impl Position {
    /// Reads a move in the long algebraic notation of the UCI description of April 2006
    /// (ADR 0027): origin, destination and, for a promotion, the lowercase piece letter (`e2e4`,
    /// `e1g1` for castling, `e7e8q`).
    ///
    /// The null move `0000` is not a move of the position and is a syntax error; castling written
    /// as the king taking its own rook (`e1h1`) is illegal, as any other king move onto its own
    /// piece (ADR 0020).
    ///
    /// # Errors
    ///
    /// [`MoveParseError::Syntax`] if the string is not in that form, [`MoveParseError::Illegal`]
    /// if it is but the move is not legal here.
    pub fn parse_uci_move(&self, s: &str) -> Result<Move, MoveParseError> {
        let bytes = s.as_bytes();
        let (squares, promotion) = match bytes.len() {
            4 => (bytes, Some(None)),
            5 => (
                &bytes[..4],
                PieceKind::from_letter(char::from(bytes[4]))
                    .filter(|&kind| !matches!(kind, PieceKind::Pawn | PieceKind::King))
                    .map(Some),
            ),
            _ => return Err(MoveParseError::Syntax),
        };
        let (from, to) = (square(&squares[..2]), square(&squares[2..]));
        let (Some(from), Some(to), Some(promotion)) = (from, to, promotion) else {
            return Err(MoveParseError::Syntax);
        };
        // The fields are compared, not the text `to_uci` prints, so a wrong printer cannot hide a
        // wrong parser.
        self.legal_moves()
            .iter()
            .find(|mv| mv.from() == from && mv.to() == to && mv.promotion() == promotion)
            .ok_or(MoveParseError::Illegal)
    }

    /// Reads a move in Standard Algebraic Notation, exactly as section 8.2.3 of the PGN standard
    /// of 12 March 1994 defines it (ADR 0020, ADR 0027):
    ///
    /// * castling as `O-O` or `O-O-O`, with the letter O;
    /// * a pawn move as its destination (`e4`), a pawn capture as the origin file, `x` and the
    ///   destination (`exd5`), and a promotion with `=` and the piece letter (`e8=Q`, `dxe8=N`);
    /// * a piece move as the piece letter, an optional origin file, rank or square, `x` exactly
    ///   when the move captures, and the destination (`Nf3`, `Nbd7`, `R1e2`, `Qh4xe1`);
    /// * then an optional `+` or `#` and an optional annotation `!`, `?`, `!!`, `??`, `!?` or
    ///   `?!`, which are not checked against the position.
    ///
    /// # Errors
    ///
    /// [`MoveParseError::Syntax`] if the string is outside this grammar,
    /// [`MoveParseError::Illegal`] if it names no legal move, a capture mark onto an empty square
    /// and a missing one before a capture included, [`MoveParseError::Ambiguous`] if it names
    /// several.
    pub fn parse_san(&self, s: &str) -> Result<Move, MoveParseError> {
        let san = strip_marks(s).ok_or(MoveParseError::Syntax)?;
        let moves = self.legal_moves();
        if let Some(side_file) = match san {
            "O-O" => Some(File::G),
            "O-O-O" => Some(File::C),
            _ => None,
        } {
            return moves
                .iter()
                .find(|mv| mv.kind() == MoveKind::Castling && mv.to().file() == side_file)
                .ok_or(MoveParseError::Illegal);
        }
        let pattern = SanPattern::parse(san.as_bytes()).ok_or(MoveParseError::Syntax)?;
        let mut matching = moves.iter().filter(|&mv| pattern.matches(self, mv));
        match (matching.next(), matching.next()) {
            (Some(mv), None) => Ok(mv),
            (Some(_), Some(_)) => Err(MoveParseError::Ambiguous),
            (None, _) => Err(MoveParseError::Illegal),
        }
    }

    /// Every legal move of the position.
    fn legal_moves(&self) -> MoveList {
        let mut moves = MoveList::new();
        self.generate::<All>(&mut moves);
        moves
    }
}

/// The move part of a SAN string: without one optional annotation and then one optional `+` or
/// `#`; `None` if more marks are left, or they come in another order.
fn strip_marks(san: &str) -> Option<&str> {
    let san = ANNOTATIONS
        .iter()
        .find_map(|annotation| san.strip_suffix(annotation))
        .unwrap_or(san);
    let san = san.strip_suffix(['+', '#']).unwrap_or(san);
    (!san.ends_with(['+', '#', '!', '?'])).then_some(san)
}

/// A SAN move other than castling, taken apart.
struct SanPattern {
    /// The kind of the moving piece; [`PieceKind::Pawn`] when SAN names none.
    piece: PieceKind,
    /// The origin file: given to disambiguate a piece move, and always for a pawn capture.
    from_file: Option<File>,
    /// The origin rank, if SAN gives it to disambiguate a piece move.
    from_rank: Option<Rank>,
    /// Whether SAN marks the move as a capture with `x`.
    capture: bool,
    /// The destination square.
    to: Square,
    /// The promotion piece, if any.
    promotion: Option<PieceKind>,
}

impl SanPattern {
    /// Takes apart a pawn move (`e4`, `exd5`, `e8=Q`) or a piece move (`Nbd7`, `Qh4xe1`); `None`
    /// if `san` is neither.
    fn parse(san: &[u8]) -> Option<Self> {
        match *san.first()? {
            b'a'..=b'h' => Self::parse_pawn(san),
            letter => Self::parse_piece(letter, &san[1..]),
        }
    }

    /// `[file x] square [= piece]`.
    fn parse_pawn(san: &[u8]) -> Option<Self> {
        let (from_file, rest) = match *san {
            [file, b'x', ref rest @ ..] => (Some(file_of(file)?), rest),
            ref rest => (None, rest),
        };
        let (to, promotion) = match *rest {
            [file, rank] => (square(&[file, rank])?, None),
            [file, rank, b'=', letter] => (
                square(&[file, rank])?,
                Some(piece_of(letter).filter(|&kind| kind != PieceKind::King)?),
            ),
            _ => return None,
        };
        Some(Self {
            piece: PieceKind::Pawn,
            from_file,
            from_rank: None,
            capture: from_file.is_some(),
            to,
            promotion,
        })
    }

    /// `letter [file] [rank] [x] square`, where `letter` names a piece other than a pawn.
    fn parse_piece(letter: u8, rest: &[u8]) -> Option<Self> {
        let piece = piece_of(letter)?;
        let (prefix, destination) = rest.split_at(rest.len().checked_sub(2)?);
        let to = square(destination)?;
        let (prefix, capture) = match prefix.strip_suffix(b"x") {
            Some(prefix) => (prefix, true),
            None => (prefix, false),
        };
        let (from_file, from_rank) = match *prefix {
            [] => (None, None),
            [file @ b'a'..=b'h'] => (Some(file_of(file)?), None),
            [rank @ b'1'..=b'8'] => (None, Some(rank_of(rank)?)),
            [file, rank] => (Some(file_of(file)?), Some(rank_of(rank)?)),
            _ => return None,
        };
        Some(Self {
            piece,
            from_file,
            from_rank,
            capture,
            to,
            promotion: None,
        })
    }

    /// Whether the legal move `mv` of `position` fits the pattern, its capture mark included.
    /// Castling never fits: SAN writes it as `O-O` or `O-O-O`.
    fn matches(&self, position: &Position, mv: Move) -> bool {
        mv.kind() != MoveKind::Castling
            && mv.to() == self.to
            && mv.promotion() == self.promotion
            && position.piece_on(mv.from()).map(Piece::kind) == Some(self.piece)
            && position.is_capture(mv) == self.capture
            && self.from_file.is_none_or(|file| mv.from().file() == file)
            && self.from_rank.is_none_or(|rank| mv.from().rank() == rank)
    }
}

/// The square written as two bytes like `e4`.
fn square(name: &[u8]) -> Option<Square> {
    let &[file, rank] = name else {
        return None;
    };
    Some(Square::from_coords(file_of(file)?, rank_of(rank)?))
}

/// The file of a letter from `a` to `h`.
fn file_of(letter: u8) -> Option<File> {
    File::from_index(letter.checked_sub(b'a')?)
}

/// The rank of a digit from `1` to `8`.
fn rank_of(digit: u8) -> Option<Rank> {
    Rank::from_index(digit.checked_sub(b'1')?)
}

/// The piece of an upper-case SAN letter: `N`, `B`, `R`, `Q` or `K`, the letters of
/// [`PieceKind::letter`] in upper case. SAN writes no letter for a pawn, so `P` is not one.
fn piece_of(letter: u8) -> Option<PieceKind> {
    if !letter.is_ascii_uppercase() {
        return None;
    }
    PieceKind::from_letter(char::from(letter.to_ascii_lowercase()))
        .filter(|&kind| kind != PieceKind::Pawn)
}

#[cfg(test)]
mod tests {
    //! UCI and SAN parsing: every kind of move, disambiguation and the errors.

    use super::*;
    use crate::testing::{KIWIPETE, position};

    /// The UCI text of the SAN move `san` in `fen`, or the error.
    fn san(fen: &str, san: &str) -> Result<String, MoveParseError> {
        position(fen).parse_san(san).map(Move::to_uci)
    }

    /// Bishop moves read with the letter `B`, with a capture mark and with the origin file when
    /// two bishops on squares of one color reach the same square.
    #[test]
    fn san_bishop_moves() {
        assert_eq!(san(KIWIPETE, "Bxa6"), Ok("e2a6".to_owned()));
        assert_eq!(san(KIWIPETE, "Bh6"), Ok("d2h6".to_owned()));
        assert_eq!(san(KIWIPETE, "Ba6"), Err(MoveParseError::Illegal));
        let bishops = "4k3/8/8/8/8/8/8/B1B1K3 w - - 0 1";
        assert_eq!(san(bishops, "Bb2"), Err(MoveParseError::Ambiguous));
        assert_eq!(san(bishops, "Bab2"), Ok("a1b2".to_owned()));
        assert_eq!(san(bishops, "Bcb2"), Ok("c1b2".to_owned()));
        assert_eq!(san(bishops, "Bd2"), Ok("c1d2".to_owned()));
    }

    /// UCI moves parse into the legal move with the right kind.
    #[test]
    fn uci_moves() {
        let kiwipete = position(KIWIPETE);
        assert_eq!(
            kiwipete.parse_uci_move("e1g1").map(Move::kind),
            Ok(MoveKind::Castling)
        );
        assert_eq!(
            kiwipete.parse_uci_move("e5f7").map(Move::to_uci),
            Ok("e5f7".to_owned())
        );
        let promotion = position("4k3/1P6/8/8/8/8/8/4K3 w - - 0 1");
        assert_eq!(
            promotion.parse_uci_move("b7b8n").map(Move::promotion),
            Ok(Some(PieceKind::Knight))
        );
        let en_passant = position("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1");
        assert_eq!(
            en_passant.parse_uci_move("e5d6").map(Move::kind),
            Ok(MoveKind::EnPassant)
        );
    }

    /// Each of the four promotions prints its own letter, and the letter reads back as the same
    /// move.
    #[test]
    fn uci_promotion_letters() {
        let position = position("4k3/P7/8/8/8/8/8/4K3 w - - 0 1");
        for (uci, kind) in [
            ("a7a8n", PieceKind::Knight),
            ("a7a8b", PieceKind::Bishop),
            ("a7a8r", PieceKind::Rook),
            ("a7a8q", PieceKind::Queen),
        ] {
            let mv = position.parse_uci_move(uci);
            assert_eq!(mv.map(Move::promotion), Ok(Some(kind)), "{uci}");
            assert_eq!(mv.map(Move::to_uci), Ok(uci.to_owned()));
        }
    }

    /// Two independent statements of one fact: the UCI text of every legal promotion ends in the
    /// letter of the piece that the move puts on the board, as the FEN of the new position shows
    /// it.
    #[test]
    fn promotion_text_names_the_piece_on_the_board() {
        for fen in [
            "4k3/P7/8/8/8/8/8/4K3 w - - 0 1",
            "r3k3/1P6/8/8/8/8/8/4K3 w - - 0 1",
            "4k3/8/8/8/8/8/1p6/R3K3 b - - 0 1",
        ] {
            let mut position = position(fen);
            for mv in &position.legal_moves() {
                if mv.promotion().is_none() {
                    continue;
                }
                let uci = mv.to_uci();
                position.make_move(mv);
                let placement = position.to_fen();
                let rank = placement
                    .split(['/', ' '])
                    .nth(usize::from(7 - mv.to().rank().index()))
                    .unwrap_or_default();
                let mut file = 0;
                let mut on_board = None;
                for c in rank.chars() {
                    match c.to_digit(10) {
                        Some(skip) => file += skip,
                        None if file == u32::from(mv.to().file().index()) => on_board = Some(c),
                        None => file += 1,
                    }
                    if on_board.is_some() {
                        break;
                    }
                }
                let on_board = on_board.map(|c| c.to_ascii_lowercase());
                assert_eq!(uci.chars().last(), on_board, "{uci} in {fen}");
                position.unmake_move();
            }
        }
    }

    /// Malformed UCI text is a syntax error, a well-formed move that is not legal is illegal.
    #[test]
    fn uci_errors() {
        let start = Position::startpos();
        for text in [
            "", "e2", "e2e", "e2e4qq", "i2e4", "e0e4", "e7e8k", "E2E4", "0000",
        ] {
            assert_eq!(
                start.parse_uci_move(text),
                Err(MoveParseError::Syntax),
                "{text}"
            );
        }
        for text in ["e2e5", "e1g1", "e7e5", "e2e4q"] {
            assert_eq!(
                start.parse_uci_move(text),
                Err(MoveParseError::Illegal),
                "{text}"
            );
        }
    }

    /// Pawn moves, piece moves, captures, castling and marks.
    #[test]
    fn san_moves() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        assert_eq!(san(start, "e4"), Ok("e2e4".to_owned()));
        assert_eq!(san(start, "Nf3"), Ok("g1f3".to_owned()));
        assert_eq!(san(KIWIPETE, "Nxd7"), Ok("e5d7".to_owned()));
        assert_eq!(san(KIWIPETE, "Nb5!?"), Ok("c3b5".to_owned()));
        assert_eq!(san(KIWIPETE, "O-O"), Ok("e1g1".to_owned()));
        assert_eq!(san(KIWIPETE, "O-O-O"), Ok("e1c1".to_owned()));
        assert_eq!(san(KIWIPETE, "dxe6"), Ok("d5e6".to_owned()));
        assert_eq!(san(KIWIPETE, "Qxf6+"), Ok("f3f6".to_owned()));
        let en_passant = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1";
        assert_eq!(san(en_passant, "exd6"), Ok("e5d6".to_owned()));
    }

    /// Promotions with `=`, with and without a capture; a king or pawn is no promotion piece, and
    /// a pawn reaching the last rank must promote.
    #[test]
    fn san_promotions() {
        let fen = "2rk4/1P6/8/8/8/8/8/4K3 w - - 0 1";
        assert_eq!(san(fen, "b8=Q+"), Ok("b7b8q".to_owned()));
        assert_eq!(san(fen, "b8=N"), Ok("b7b8n".to_owned()));
        assert_eq!(san(fen, "bxc8=R"), Ok("b7c8r".to_owned()));
        assert_eq!(san(fen, "b8"), Err(MoveParseError::Illegal));
        assert_eq!(san(fen, "b8=K"), Err(MoveParseError::Syntax));
        assert_eq!(san(fen, "b8=P"), Err(MoveParseError::Syntax));
        assert_eq!(san(fen, "Nb8=Q"), Err(MoveParseError::Syntax));
        assert_eq!(san(KIWIPETE, "a3=Q"), Err(MoveParseError::Illegal));
    }

    /// Two pieces that reach the same square need the origin file or rank.
    #[test]
    fn san_disambiguation() {
        let rooks = "4k3/8/8/R7/8/8/8/R3K3 w - - 0 1";
        assert_eq!(san(rooks, "Ra3"), Err(MoveParseError::Ambiguous));
        assert_eq!(san(rooks, "R1a3"), Ok("a1a3".to_owned()));
        assert_eq!(san(rooks, "R5a3"), Ok("a5a3".to_owned()));
        let knights = "4k3/8/8/8/8/8/8/1N2KN2 w - - 0 1";
        assert_eq!(san(knights, "Nd2"), Err(MoveParseError::Ambiguous));
        assert_eq!(san(knights, "Nbd2"), Ok("b1d2".to_owned()));
        assert_eq!(san(knights, "Nf1d2"), Ok("f1d2".to_owned()));
    }

    /// `text` is rejected in `fen` with `error`, and `fixed`, the same move written by the
    /// grammar, is read as the UCI move `uci`: `text` breaks only one rule.
    fn breaks_one_rule(fen: &str, text: &str, error: MoveParseError, fixed: &str, uci: &str) {
        assert_eq!(san(fen, text), Err(error), "{text}");
        assert_eq!(san(fen, fixed), Ok(uci.to_owned()), "{fixed}");
    }

    /// A rook on d1 with d4 empty, and the same rook with a black pawn on d4.
    const ROOK_TO_EMPTY: &str = "4k3/8/8/8/8/8/8/3RK3 w - - 0 1";
    /// A rook on d1 that can take the pawn on d4.
    const ROOK_TO_PAWN: &str = "4k3/8/8/8/3p4/8/8/3RK3 w - - 0 1";
    /// A white pawn on d4 that can take on e5, and one on b4 that can take on c5.
    const PAWN_CAPTURES: &str = "4k3/8/8/2p1p3/1P1P4/8/8/4K3 w - - 0 1";

    /// Castling is written with the letter O, not the digit 0.
    #[test]
    fn san_castling_uses_the_letter_o() {
        breaks_one_rule(KIWIPETE, "0-0", MoveParseError::Syntax, "O-O", "e1g1");
        breaks_one_rule(KIWIPETE, "0-0-0", MoveParseError::Syntax, "O-O-O", "e1c1");
    }

    /// A promotion is written with `=` before the piece letter.
    #[test]
    fn san_promotion_needs_the_equals_sign() {
        let fen = "4k3/8/8/8/8/8/1p6/4K3 b - - 0 1";
        breaks_one_rule(fen, "b1Q", MoveParseError::Syntax, "b1=Q", "b2b1q");
        let fen = "k7/4P3/8/8/8/8/8/4K3 w - - 0 1";
        breaks_one_rule(fen, "e8Q", MoveParseError::Syntax, "e8=Q+", "e7e8q");
    }

    /// A capture mark onto an empty square names no legal move.
    #[test]
    fn san_capture_mark_needs_a_capture() {
        breaks_one_rule(
            ROOK_TO_EMPTY,
            "Rxd4",
            MoveParseError::Illegal,
            "Rd4",
            "d1d4",
        );
    }

    /// A capture without its mark names no legal move.
    #[test]
    fn san_capture_needs_the_mark() {
        breaks_one_rule(ROOK_TO_PAWN, "Rd4", MoveParseError::Illegal, "Rxd4", "d1d4");
    }

    /// The origin of a piece move is a file, a rank or a square, not two ranks.
    #[test]
    fn san_origin_is_one_file_rank_or_square() {
        let fen = "4k3/8/8/8/8/8/8/4KN2 w - - 0 1";
        breaks_one_rule(fen, "N12e3", MoveParseError::Syntax, "N1e3", "f1e3");
        breaks_one_rule(fen, "Nff1e3", MoveParseError::Syntax, "Nf1e3", "f1e3");
    }

    /// A pawn capture starts with the origin file, not a rank.
    #[test]
    fn san_pawn_capture_starts_with_a_file() {
        breaks_one_rule(
            PAWN_CAPTURES,
            "4xc5",
            MoveParseError::Syntax,
            "bxc5",
            "b4c5",
        );
        breaks_one_rule(
            PAWN_CAPTURES,
            "6xc5",
            MoveParseError::Syntax,
            "bxc5",
            "b4c5",
        );
    }

    /// A pawn capture names its origin file.
    #[test]
    fn san_pawn_capture_needs_the_origin_file() {
        breaks_one_rule(PAWN_CAPTURES, "xe5", MoveParseError::Syntax, "dxe5", "d4e5");
    }

    /// A pawn move is not written as two squares.
    #[test]
    fn san_pawn_move_is_not_two_squares() {
        breaks_one_rule(
            PAWN_CAPTURES,
            "d4e5",
            MoveParseError::Syntax,
            "dxe5",
            "d4e5",
        );
        breaks_one_rule(PAWN_CAPTURES, "d4d5", MoveParseError::Syntax, "d5", "d4d5");
    }

    /// SAN writes no letter for a pawn.
    #[test]
    fn san_pawn_has_no_letter() {
        breaks_one_rule(
            PAWN_CAPTURES,
            "Pxe5",
            MoveParseError::Syntax,
            "dxe5",
            "d4e5",
        );
        breaks_one_rule(PAWN_CAPTURES, "Pd5", MoveParseError::Syntax, "d5", "d4d5");
    }

    /// A pawn move that does not capture names no origin file.
    #[test]
    fn san_pawn_push_has_no_origin_file() {
        breaks_one_rule(PAWN_CAPTURES, "dd5", MoveParseError::Syntax, "d5", "d4d5");
    }

    /// One check mark and then one annotation may follow the move, in this order.
    #[test]
    fn san_marks_follow_the_move_in_order() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        for text in ["e4+", "e4#", "e4!", "e4??", "e4!?", "e4?!", "e4+!!", "e4#?"] {
            assert_eq!(san(start, text), Ok("e2e4".to_owned()), "{text}");
        }
        for text in ["e4!+", "e4++", "e4+#", "e4!!!", "e4?!?", "e4 +", "+e4"] {
            assert_eq!(san(start, text), Err(MoveParseError::Syntax), "{text}");
        }
    }

    /// `0000`, the null move of UCI, is a syntax error, and `e1h1`, castling written as the king
    /// taking its own rook, is illegal (ADR 0020).
    #[test]
    fn uci_null_move_and_king_takes_rook() {
        let kiwipete = position(KIWIPETE);
        assert_eq!(kiwipete.parse_uci_move("0000"), Err(MoveParseError::Syntax));
        assert_eq!(
            kiwipete.parse_uci_move("e1h1"),
            Err(MoveParseError::Illegal)
        );
        assert_eq!(
            kiwipete.parse_uci_move("e1a1"),
            Err(MoveParseError::Illegal)
        );
        assert_eq!(
            kiwipete.parse_uci_move("e1g1").map(Move::kind),
            Ok(MoveKind::Castling)
        );
    }

    /// Text that is not SAN is a syntax error; SAN that matches no legal move is illegal.
    #[test]
    fn san_errors() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        for text in ["", "Z", "Nf9", "Xe4", "e", "N1ff3", "Pe4"] {
            assert_eq!(san(start, text), Err(MoveParseError::Syntax), "{text}");
        }
        for text in ["e5", "Nd4", "O-O", "Ke2", "exd5"] {
            assert_eq!(san(start, text), Err(MoveParseError::Illegal), "{text}");
        }
        assert_eq!(MoveParseError::Ambiguous.to_string(), "ambiguous move");
    }
}
