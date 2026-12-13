//! The judge of `cargo xtask match` (ADR 0047): reads the games of a PGN file and replays each
//! one with `shakmaty`, a library independent of the engine. A game passes when every move is
//! legal and it ends in a position that ends the game under the FIDE Laws, with the result that
//! position gives.

use std::fmt;

use anyhow::{Context, Result, bail, ensure};
use shakmaty::fen::{Epd, Fen};
use shakmaty::san::SanPlus;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, Position};

/// One game of a PGN file, as written: its tags, its moves in SAN and the result after them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    /// The tag pairs, in order.
    pub tags: Vec<(String, String)>,
    /// The moves, in SAN, without move numbers, comments or annotations.
    pub moves: Vec<String>,
    /// The result token at the end of the movetext, if any.
    pub result: Option<String>,
}

impl Game {
    /// The value of the tag `name`.
    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// How a game ended under the rules.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The side to move is checkmated.
    Checkmate,
    /// The side to move has no legal move and is not in check.
    Stalemate,
    /// Neither side can checkmate by any series of legal moves.
    InsufficientMaterial,
    /// A hundred half-moves without a capture or a pawn move.
    FiftyMoves,
    /// The same position for the third time.
    Threefold,
}

/// The name for the report.
impl fmt::Display for Ending {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Checkmate => "checkmate",
            Self::Stalemate => "stalemate",
            Self::InsufficientMaterial => "insufficient material",
            Self::FiftyMoves => "fifty-move rule",
            Self::Threefold => "threefold repetition",
        })
    }
}

/// The tokens that end the movetext of a game.
const RESULTS: [&str; 4] = ["1-0", "0-1", "1/2-1/2", "*"];

/// The games of the PGN `text`.
///
/// # Errors
///
/// A tag pair that is not `[Name "value"]`, or movetext before the first tag.
pub fn parse(text: &str) -> Result<Vec<Game>> {
    let mut games: Vec<Game> = Vec::new();
    let mut in_movetext = true;
    let mut movetext = String::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(tag) = trimmed.strip_prefix('[') {
            if in_movetext {
                finish(games.last_mut(), &movetext)?;
                movetext.clear();
                games.push(Game {
                    tags: Vec::new(),
                    moves: Vec::new(),
                    result: None,
                });
                in_movetext = false;
            }
            let pair = tag_pair(tag).with_context(|| format!("line {}: {line:?}", index + 1))?;
            if let Some(game) = games.last_mut() {
                game.tags.push(pair);
            }
        } else if !trimmed.is_empty() {
            ensure!(
                !games.is_empty(),
                "line {}: movetext before any tag",
                index + 1
            );
            in_movetext = true;
            movetext.push_str(line);
            movetext.push('\n');
        }
    }
    finish(games.last_mut(), &movetext)?;
    Ok(games)
}

/// The name and value of a tag pair, after its `[`.
fn tag_pair(tag: &str) -> Result<(String, String)> {
    let inner = tag
        .strip_suffix(']')
        .context("a tag pair without `]`")?
        .trim();
    let (name, quoted) = inner
        .split_once(char::is_whitespace)
        .context("a tag pair without a value")?;
    let quoted = quoted.trim();
    let value = quoted
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .context("a tag value without quotes")?;
    Ok((
        name.to_owned(),
        value.replace("\\\"", "\"").replace("\\\\", "\\"),
    ))
}

/// Reads `movetext` into the moves and the result of `game`.
fn finish(game: Option<&mut Game>, movetext: &str) -> Result<()> {
    let Some(game) = game else {
        return Ok(());
    };
    for token in tokens(movetext)? {
        if RESULTS.contains(&token) {
            game.result = Some(token.to_owned());
            continue;
        }
        // A move number, `12.` or `12...`, possibly joined to the move after it.
        let token = token.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let token = token.trim_end_matches(['!', '?']);
        if token.is_empty() || token.starts_with('$') {
            continue;
        }
        ensure!(
            game.result.is_none(),
            "move `{token}` after the result of the game"
        );
        game.moves.push(token.to_owned());
    }
    Ok(())
}

/// The words of `movetext` outside comments and variations.
fn tokens(movetext: &str) -> Result<Vec<&str>> {
    let mut tokens = Vec::new();
    let mut start = None;
    let mut depth = 0_usize;
    let mut chars = movetext.char_indices();
    while let Some((at, c)) = chars.next() {
        let word_ends = matches!(c, '{' | ';' | '(' | ')') || c.is_whitespace();
        if !word_ends {
            start = start.or(Some(at));
            continue;
        }
        if let Some(from) = start.take()
            && depth == 0
        {
            tokens.push(&movetext[from..at]);
        }
        match c {
            '{' => {
                chars
                    .by_ref()
                    .find(|&(_, c)| c == '}')
                    .context("a comment without `}`")?;
            }
            ';' => {
                chars.by_ref().find(|&(_, c)| c == '\n');
            }
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1).context("`)` without `(`")?,
            _ => {}
        }
    }
    if let Some(from) = start
        && depth == 0
    {
        tokens.push(&movetext[from..]);
    }
    ensure!(depth == 0, "`(` without `)`");
    Ok(tokens)
}

/// The position a game starts from: its `FEN` tag, or the standard start.
///
/// # Errors
///
/// A `FEN` tag that is not a legal position.
pub fn start(game: &Game) -> Result<Chess> {
    match game.tag("FEN") {
        None => Ok(Chess::default()),
        Some(fen) => Fen::from_ascii(fen.as_bytes())
            .with_context(|| format!("FEN `{fen}`"))?
            .into_position(CastlingMode::Standard)
            .with_context(|| format!("FEN `{fen}` is not a legal position")),
    }
}

/// The position `pos` as an EPD with only a legal en passant square: equal for the positions
/// that the FIDE Laws count as the same for a repetition.
pub fn key(pos: &Chess) -> String {
    Epd::from_position(pos, EnPassantMode::Legal).to_string()
}

/// Replays `game` and returns how it ended and in how many half-moves.
///
/// # Errors
///
/// A move that is not legal where it is played, a game that stops in a position that does not end
/// it, or a result other than the one the final position gives.
pub fn judge(game: &Game) -> Result<(Ending, usize)> {
    let mut pos = start(game)?;
    let mut seen = vec![key(&pos)];
    for (ply, text) in game.moves.iter().enumerate() {
        let mv = SanPlus::from_ascii(text.as_bytes())
            .ok()
            .and_then(|san| san.san.to_move(&pos).ok())
            .with_context(|| {
                format!(
                    "half-move {} `{text}` is not a legal move in {}",
                    ply + 1,
                    key(&pos)
                )
            })?;
        pos.play_unchecked(mv);
        seen.push(key(&pos));
    }
    let last = seen.last().map_or("", String::as_str);
    let ending = if pos.legal_moves().is_empty() {
        if pos.is_check() {
            Ending::Checkmate
        } else {
            Ending::Stalemate
        }
    } else if pos.is_insufficient_material() {
        Ending::InsufficientMaterial
    } else if pos.halfmoves() >= 100 {
        Ending::FiftyMoves
    } else if seen.iter().filter(|seen| seen.as_str() == last).count() >= 3 {
        Ending::Threefold
    } else {
        bail!(
            "the game stops after {} half-moves in {last}, which does not end it",
            game.moves.len()
        );
    };
    let expected = match (ending, pos.turn()) {
        (Ending::Checkmate, Color::White) => "0-1",
        (Ending::Checkmate, Color::Black) => "1-0",
        _ => "1/2-1/2",
    };
    let tagged = game.tag("Result").context("no `Result` tag")?;
    ensure!(
        tagged == expected,
        "the game ends by {ending}, which gives {expected}, but its result is {tagged}"
    );
    if let Some(result) = &game.result {
        ensure!(
            result == expected,
            "the movetext ends with {result}, but the game ends by {ending}, which gives {expected}"
        );
    }
    Ok((ending, game.moves.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game in the form fastchess writes, from `fen` if any, with comments after the moves.
    fn pgn(fen: Option<&str>, moves: &str, result: &str) -> String {
        let setup = fen.map_or_else(String::new, |fen| {
            format!("[SetUp \"1\"]\n[FEN \"{fen}\"]\n")
        });
        format!(
            "[Event \"Fastchess Tournament\"]\n[White \"beast-a\"]\n[Black \"beast-b\"]\n\
             [Result \"{result}\"]\n{setup}[Termination \"normal\"]\n\n{moves} {result}\n\n"
        )
    }

    /// The verdict on the one game of `text`.
    fn verdict(text: &str) -> Result<(Ending, usize)> {
        let games = parse(text)?;
        assert_eq!(games.len(), 1, "{games:?}");
        judge(&games[0])
    }

    /// Fool's mate, with fastchess comments, move numbers, a NAG and a variation.
    const FOOLS_MATE: &str = "1. f3 {+0.12/9 0.050s} e5 {-0.10/8 0.049s} 2. g4 $2 \
                              {+0.05/7 0.051s, pv=\"g4 Qh4\"} (2. e4) 2... Qh4# {+M1/2 0.001s}";

    /// Every way a game ends by the rules, with the result it gives.
    #[test]
    fn games_that_end_by_the_rules() {
        assert_eq!(
            verdict(&pgn(None, FOOLS_MATE, "0-1")).ok(),
            Some((Ending::Checkmate, 4))
        );
        let stalemate = pgn(Some("7k/8/6K1/8/8/8/8/5Q2 w - - 0 1"), "1. Qf7", "1/2-1/2");
        assert_eq!(verdict(&stalemate).ok(), Some((Ending::Stalemate, 1)));
        let bare = pgn(
            Some("8/8/4k3/8/8/4n3/8/K1B5 w - - 0 1"),
            "1. Bxe3",
            "1/2-1/2",
        );
        assert_eq!(verdict(&bare).ok(), Some((Ending::InsufficientMaterial, 1)));
        let fifty = pgn(
            Some("4k3/8/8/8/8/8/R7/4K3 w - - 99 80"),
            "80. Ra3",
            "1/2-1/2",
        );
        assert_eq!(verdict(&fifty).ok(), Some((Ending::FiftyMoves, 1)));
        let shuffle = "1. Nf3 Nf6 2. Ng1 Ng8 3. Nf3 Nf6 4. Ng1 Ng8";
        assert_eq!(
            verdict(&pgn(None, shuffle, "1/2-1/2")).ok(),
            Some((Ending::Threefold, 8))
        );
        let white_mates = pgn(Some("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1"), "1. Ra8#", "1-0");
        assert_eq!(verdict(&white_mates).ok(), Some((Ending::Checkmate, 1)));
    }

    /// An illegal move, a game cut off before its end, and a result the final position does not
    /// give are all rejected.
    #[test]
    fn games_that_break_the_rules() {
        let cases = [
            (pgn(None, "1. e4 e5 2. Ke3", "*"), "not a legal move"),
            (pgn(None, "1. e4 e5 2. Nf3", "1-0"), "does not end it"),
            (pgn(None, "1. f3 e5 2. g4", "0-1"), "does not end it"),
            (pgn(None, FOOLS_MATE, "1-0"), "gives 0-1"),
            (pgn(None, FOOLS_MATE, "1/2-1/2"), "gives 0-1"),
            (
                pgn(None, "1. Nf3 Nf6 2. Ng1 Ng8 3. Nf3 Nf6 4. Ng1", "1/2-1/2"),
                "does not end it",
            ),
            (
                pgn(
                    Some("4k3/8/8/8/8/8/R7/4K3 w - - 98 80"),
                    "80. Ra3",
                    "1/2-1/2",
                ),
                "does not end it",
            ),
            (pgn(None, "1. e4 e5 2. Nf9", "*"), "not a legal move"),
        ];
        for (text, message) in cases {
            let Err(error) = verdict(&text) else {
                panic!("accepted:\n{text}");
            };
            assert!(format!("{error:#}").contains(message), "{error:#}\n{text}");
        }
        let mismatched =
            pgn(None, FOOLS_MATE, "0-1").replace("Qh4# {+M1/2 0.001s} 0-1", "Qh4# 1-0");
        assert!(verdict(&mismatched).is_err());
        let no_result = pgn(None, FOOLS_MATE, "0-1").replace("[Result \"0-1\"]\n", "");
        assert!(verdict(&no_result).is_err());
    }

    /// Several games split at their tags; tag values may hold escaped quotes.
    #[test]
    fn parses_games_and_tags() {
        let text = format!(
            "{}{}",
            pgn(None, "1. e4 e5", "*"),
            pgn(None, "1. d4", "*").replace("beast-b", "beast \\\"b\\\"")
        );
        let games = parse(&text).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].moves, ["e4", "e5"]);
        assert_eq!(games[1].moves, ["d4"]);
        assert_eq!(games[1].tag("Black"), Some("beast \"b\""));
        assert_eq!(games[0].result.as_deref(), Some("*"));
        assert!(parse("1. e4 e5 *\n").is_err());
        assert!(parse("[White beast]\n\n*\n").is_err());
        assert!(parse("[White \"a\"]\n\n1. e4 {unclosed\n").is_err());
        assert!(parse("[White \"a\"]\n\n1. e4 * 2. e5\n").is_err());
        assert!(parse("[White \"a\"]\n\n1. e4 (1. d4\n").is_err());
        assert!(parse("[White \"a\"]\n\n1. e4 ) e5\n").is_err());
        let games = parse("[White \"a\"]\n\n1. e4 (1. d4 d5 (1... Nf6)) ; a remark\n1... e5 *\n");
        assert_eq!(
            games.ok().map(|g| g[0].moves.clone()),
            Some(vec!["e4".to_owned(), "e5".to_owned()])
        );
    }

    /// The key of a position ignores an en passant square that no pawn can use.
    #[test]
    fn repetition_key() {
        let mut pos = Chess::default();
        let mv = SanPlus::from_ascii(b"e4")
            .ok()
            .and_then(|san| san.san.to_move(&pos).ok())
            .unwrap_or_else(|| panic!("e4 is legal"));
        pos.play_unchecked(mv);
        assert_eq!(
            key(&pos),
            "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq -"
        );
    }
}
