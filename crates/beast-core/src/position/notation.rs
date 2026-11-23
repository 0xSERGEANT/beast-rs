//! Reading moves in text: [`Position::parse_uci_move`] for the long algebraic notation of UCI
//! (`e2e4`, `e7e8q`) and [`Position::parse_san`] for Standard Algebraic Notation from PGN (`Nf3`,
//! `exd5`, `O-O`, `e8=Q+`). Both return only legal moves of the position.

use std::error::Error;
use std::fmt;

use super::{All, Position};
use crate::types::{File, Move, MoveKind, MoveList, Piece, PieceKind, Rank, Square};

/// Why a string is not a legal move of the position.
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

impl Position {
    /// Reads a move in the long algebraic notation of UCI: origin, destination and, for a
    /// promotion, the lowercase piece letter (`e2e4`, `e1g1` for castling, `e7e8q`).
    ///
    /// # Errors
    ///
    /// [`MoveParseError::Syntax`] if the string is not in that form, [`MoveParseError::Illegal`]
    /// if it is but the move is not legal here.
    pub fn parse_uci_move(&self, s: &str) -> Result<Move, MoveParseError> {
        let bytes = s.as_bytes();
        let well_formed = matches!(bytes.len(), 4 | 5)
            && square(&bytes[..2]).is_some()
            && square(&bytes[2..4]).is_some()
            && bytes.get(4).is_none_or(|letter| b"nbrq".contains(letter));
        if !well_formed {
            return Err(MoveParseError::Syntax);
        }
        self.legal_moves()
            .iter()
            .find(|mv| mv.to_uci() == s)
            .ok_or(MoveParseError::Illegal)
    }

    /// Reads a move in Standard Algebraic Notation, as PGN writes it: `e4`, `exd5`, `Nbd7`,
    /// `R1e2`, `Qh4xe1`, `e8=Q`, `O-O`, `O-O-O`. Check and annotation marks (`+`, `#`, `!`, `?`)
    /// are ignored, `0-0` is accepted for castling, and the `=` of a promotion may be left out.
    ///
    /// # Errors
    ///
    /// [`MoveParseError::Syntax`] if the string is not SAN, [`MoveParseError::Illegal`] if no
    /// legal move matches it, [`MoveParseError::Ambiguous`] if several do.
    pub fn parse_san(&self, s: &str) -> Result<Move, MoveParseError> {
        let san = s.trim_end_matches(['+', '#', '!', '?']);
        let moves = self.legal_moves();
        if let Some(side_file) = match san {
            "O-O" | "0-0" => Some(File::G),
            "O-O-O" | "0-0-0" => Some(File::C),
            _ => None,
        } {
            return moves
                .iter()
                .find(|mv| mv.kind() == MoveKind::Castling && mv.to().file() == side_file)
                .ok_or(MoveParseError::Illegal);
        }
        let pattern = SanPattern::parse(san).ok_or(MoveParseError::Syntax)?;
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

/// A SAN move other than castling, taken apart.
struct SanPattern {
    /// The kind of the moving piece; [`PieceKind::Pawn`] when SAN names none.
    piece: PieceKind,
    /// The origin file, if SAN gives it to disambiguate (or, for a pawn capture, always).
    from_file: Option<File>,
    /// The origin rank, if SAN gives it to disambiguate.
    from_rank: Option<Rank>,
    /// The destination square.
    to: Square,
    /// The promotion piece, if any.
    promotion: Option<PieceKind>,
}

impl SanPattern {
    /// Takes apart `[piece][file][rank][x]square[=promotion]`; `None` if `san` does not have that
    /// shape.
    fn parse(san: &str) -> Option<Self> {
        let mut bytes = san.as_bytes();
        let piece = match bytes.first() {
            Some(&letter) if letter.is_ascii_uppercase() => {
                bytes = &bytes[1..];
                Some(piece_kind(letter)?).filter(|&kind| kind != PieceKind::Pawn)?
            }
            _ => PieceKind::Pawn,
        };
        let mut promotion = None;
        if let Some((&last, rest)) = bytes.split_last()
            && last.is_ascii_uppercase()
        {
            promotion = Some(
                piece_kind(last)
                    .filter(|&kind| !matches!(kind, PieceKind::Pawn | PieceKind::King))?,
            );
            bytes = rest.strip_suffix(b"=").unwrap_or(rest);
        }
        let split = bytes.len().checked_sub(2)?;
        let (prefix, destination) = bytes.split_at(split);
        let to = square(destination)?;
        let prefix = prefix.strip_suffix(b"x").unwrap_or(prefix);
        let (mut from_file, mut from_rank) = (None, None);
        for &c in prefix {
            match c {
                b'a'..=b'h' if from_file.is_none() && from_rank.is_none() => {
                    from_file = File::from_index(c - b'a');
                }
                b'1'..=b'8' if from_rank.is_none() => from_rank = Rank::from_index(c - b'1'),
                _ => return None,
            }
        }
        (promotion.is_none() || piece == PieceKind::Pawn).then_some(Self {
            piece,
            from_file,
            from_rank,
            to,
            promotion,
        })
    }

    /// Whether the legal move `mv` of `position` fits the pattern. Castling never fits: SAN writes
    /// it as `O-O` or `O-O-O`.
    fn matches(&self, position: &Position, mv: Move) -> bool {
        mv.kind() != MoveKind::Castling
            && mv.to() == self.to
            && mv.promotion() == self.promotion
            && position.piece_on(mv.from()).map(Piece::kind) == Some(self.piece)
            && self.from_file.is_none_or(|file| mv.from().file() == file)
            && self.from_rank.is_none_or(|rank| mv.from().rank() == rank)
    }
}

/// The square written as two bytes like `e4`.
fn square(name: &[u8]) -> Option<Square> {
    let &[file, rank] = name else {
        return None;
    };
    Some(Square::from_coords(
        File::from_index(file.checked_sub(b'a')?)?,
        Rank::from_index(rank.checked_sub(b'1')?)?,
    ))
}

/// The piece kind of an uppercase SAN letter: `N`, `B`, `R`, `Q`, `K`, or `P`.
const fn piece_kind(letter: u8) -> Option<PieceKind> {
    match letter {
        b'P' => Some(PieceKind::Pawn),
        b'N' => Some(PieceKind::Knight),
        b'B' => Some(PieceKind::Bishop),
        b'R' => Some(PieceKind::Rook),
        b'Q' => Some(PieceKind::Queen),
        b'K' => Some(PieceKind::King),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    //! UCI and SAN parsing: every kind of move, disambiguation and the errors.

    use super::*;

    /// Kiwipete, a position with every kind of move.
    const KIWIPETE: &str = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";

    /// The position of `fen`, which the tests know to be valid.
    fn position(fen: &str) -> Position {
        Position::from_fen(fen).unwrap_or_else(|err| panic!("{fen}: {err}"))
    }

    /// The UCI text of the SAN move `san` in `fen`, or the error.
    fn san(fen: &str, san: &str) -> Result<String, MoveParseError> {
        position(fen).parse_san(san).map(Move::to_uci)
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
        assert_eq!(san(KIWIPETE, "0-0-0"), Ok("e1c1".to_owned()));
        assert_eq!(san(KIWIPETE, "dxe6"), Ok("d5e6".to_owned()));
        assert_eq!(san(KIWIPETE, "Qxf6+"), Ok("f3f6".to_owned()));
        let en_passant = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1";
        assert_eq!(san(en_passant, "exd6"), Ok("e5d6".to_owned()));
    }

    /// Promotions with and without `=`; a king or pawn is no promotion piece.
    #[test]
    fn san_promotions() {
        let fen = "3k4/1P6/8/8/8/8/8/4K3 w - - 0 1";
        assert_eq!(san(fen, "b8=Q+"), Ok("b7b8q".to_owned()));
        assert_eq!(san(fen, "b8N"), Ok("b7b8n".to_owned()));
        assert_eq!(san(fen, "b8"), Err(MoveParseError::Illegal));
        assert_eq!(san(fen, "b8=K"), Err(MoveParseError::Syntax));
        assert_eq!(san(fen, "Nb8=Q"), Err(MoveParseError::Syntax));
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
