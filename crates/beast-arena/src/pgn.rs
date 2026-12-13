//! The PGN reader of the arena: the games that fastchess writes, each its tags and its moves in
//! SAN, without checking a move (ADR 0062).

use anyhow::{Context, Result, bail, ensure};

/// The results a game can end with, in the `Result` tag and at the end of its moves.
const RESULTS: [&str; 4] = ["1-0", "0-1", "1/2-1/2", "*"];

/// One game of a PGN.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Game {
    /// The tags, in the order of the file.
    pub(crate) tags: Vec<(String, String)>,
    /// The moves in SAN, without move numbers, comments and the result.
    pub(crate) moves: Vec<String>,
}

impl Game {
    /// The value of the tag `name`, if the game has it.
    pub(crate) fn tag(&self, name: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|(tag, _)| tag == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The games of the PGN `text`, in order.
///
/// A game is its tag lines, `[Name "value"]`, and the move text after them: move numbers such as
/// `12.` or `12...`, the moves, comments in braces or after `;`, numeric annotations such as `$1`,
/// and the result last.
///
/// # Errors
///
/// When a tag line is malformed, a game has no tags, no `Result` tag, no result at the end of its
/// moves or a different one from its tag, a comment is not closed, or the move text holds a
/// variation, which fastchess never writes; the error names the game by its position in the file.
pub(crate) fn parse(text: &str) -> Result<Vec<Game>> {
    let mut games = Vec::new();
    let mut tags = Vec::new();
    let mut movetext = String::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.starts_with('[') {
            if !movetext.trim().is_empty() {
                games.push(finish(games.len(), std::mem::take(&mut tags), &movetext)?);
                movetext.clear();
            }
            tags.push(tag(line).with_context(|| format!("line {}", index + 1))?);
        } else {
            movetext.push_str(line);
            movetext.push('\n');
        }
    }
    if !tags.is_empty() || !movetext.trim().is_empty() {
        games.push(finish(games.len(), tags, &movetext)?);
    }
    Ok(games)
}

/// The tag of the line `line`: `[Name "value"]`, with `\"` and `\\` in the value.
fn tag(line: &str) -> Result<(String, String)> {
    let inner = line
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .with_context(|| format!("`{line}` is not a tag"))?;
    let (name, value) = inner
        .split_once(' ')
        .with_context(|| format!("`{line}` is not a tag"))?;
    let value = value
        .trim()
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .with_context(|| format!("the value of `{line}` is not quoted"))?;
    ensure!(!name.is_empty(), "`{line}` has no tag name");
    Ok((
        name.to_owned(),
        value.replace("\\\"", "\"").replace("\\\\", "\\"),
    ))
}

/// The game `number` (0 first) of the tags `tags` and the move text `movetext`.
fn finish(number: usize, tags: Vec<(String, String)>, movetext: &str) -> Result<Game> {
    let game = number + 1;
    ensure!(!tags.is_empty(), "game {game} has no tags");
    let (moves, result) = moves(movetext).with_context(|| format!("game {game}"))?;
    let game_tags = Game {
        tags,
        moves: Vec::new(),
    };
    let tagged = game_tags
        .tag("Result")
        .with_context(|| format!("game {game} has no `Result` tag"))?;
    ensure!(
        tagged == result,
        "game {game} ends with {result}, and its `Result` tag is {tagged}"
    );
    Ok(Game { moves, ..game_tags })
}

/// The moves and the result of the move text `text`.
fn moves(text: &str) -> Result<(Vec<String>, String)> {
    let mut words = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(['{', ';']) {
        words.extend(rest[..start].split_whitespace());
        let after = &rest[start + 1..];
        let end = if rest[start..].starts_with('{') {
            after.find('}').context("a comment is not closed")? + 1
        } else {
            after.find('\n').unwrap_or(after.len())
        };
        rest = &after[end..];
    }
    words.extend(rest.split_whitespace());
    let mut moves = Vec::new();
    let mut result = None;
    for word in words {
        ensure!(result.is_none(), "`{word}` follows the result");
        if RESULTS.contains(&word) {
            result = Some(word.to_owned());
            continue;
        }
        if word.starts_with('(') || word.ends_with(')') {
            bail!("a variation, `{word}`, is not read");
        }
        if word.starts_with('$') {
            continue;
        }
        let san = word.trim_start_matches(|c: char| c.is_ascii_digit());
        let san = if san.len() < word.len() {
            san.trim_start_matches('.')
        } else {
            san
        };
        if !san.is_empty() {
            moves.push(san.to_owned());
        }
    }
    let result = result.context("the moves end without a result")?;
    Ok((moves, result))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two games in the form fastchess writes them: tags, a blank line, moves with comments.
    const TWO: &str = "\
[Event \"Fastchess Tournament\"]
[Round \"1\"]
[White \"a\"]
[Black \"b\"]
[Result \"1-0\"]
[FEN \"4k3/8/8/8/8/8/8/4K2R w K - 0 1\"]

1. Rh8+ {+3.10/7 0.051s} Kd7 {-3.10/7 0.050s} 2. Rh7+ {+M5/9, 0.050s} Kd6 3. Kd2
; a comment to the end of the line
1-0

[Event \"Fastchess Tournament\"]
[Round \"1\"]
[White \"b\"]
[Black \"a\"]
[Result \"1/2-1/2\"]

1. e4 $1 e5 2.Nf3 Nc6 3... a6 1/2-1/2
";

    /// The tags and moves of both games, without numbers, comments and annotations.
    #[test]
    fn reads_games_as_fastchess_writes_them() {
        let games = parse(TWO).unwrap_or_else(|error| panic!("{error:#}"));
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].tag("White"), Some("a"));
        assert_eq!(games[0].tag("Round"), Some("1"));
        assert_eq!(games[0].tag("FEN"), Some("4k3/8/8/8/8/8/8/4K2R w K - 0 1"));
        assert_eq!(games[0].tag("Opening"), None);
        assert_eq!(games[0].moves, ["Rh8+", "Kd7", "Rh7+", "Kd6", "Kd2"]);
        assert_eq!(games[1].tag("Result"), Some("1/2-1/2"));
        assert_eq!(games[1].moves, ["e4", "e5", "Nf3", "Nc6", "a6"]);
    }

    /// A tag value keeps escaped quotes and backslashes, and an empty text has no games.
    #[test]
    fn tags_and_empty_text() {
        assert_eq!(
            tag(r#"[Event "a \"b\" \\c"]"#).ok(),
            Some(("Event".to_owned(), r#"a "b" \c"#.to_owned()))
        );
        assert_eq!(parse("").ok(), Some(Vec::new()));
        assert_eq!(parse("\n\n").ok(), Some(Vec::new()));
        let unfinished = parse("[Result \"*\"]\n\n*\n").unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!(unfinished[0].moves, Vec::<String>::new());
    }

    /// Every malformed game is refused with its problem.
    #[test]
    fn refused_games() {
        let header = "[Result \"1-0\"]\n";
        for (text, problem) in [
            (format!("{header}\n1. e4 e5"), "without a result"),
            (format!("{header}\n1. e4 0-1"), "its `Result` tag is 1-0"),
            (format!("{header}\n1. e4 1-0 e5"), "follows the result"),
            (format!("{header}\n1. e4 {{open 1-0"), "not closed"),
            (format!("{header}\n1. e4 (1. d4) 1-0"), "variation"),
            ("[White \"a\"]\n\n1. e4 1-0".to_owned(), "no `Result` tag"),
            ("1. e4 1-0".to_owned(), "no tags"),
            ("[Result 1-0]\n\n1-0".to_owned(), "not quoted"),
            ("[Result]\n\n1-0".to_owned(), "not a tag"),
            ("[Result \"1-0\"\n\n1-0".to_owned(), "not a tag"),
            (format!("{header}\n1-0\n{header}\n1. e4"), "game 2"),
        ] {
            let Err(error) = parse(&text) else {
                panic!("accepted:\n{text}");
            };
            let message = format!("{error:#}");
            assert!(message.contains(problem), "{problem}: {message}");
        }
    }
}
