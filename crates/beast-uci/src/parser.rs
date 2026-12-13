//! The UCI command parser (ADR 0045): a pure function from a line to a [`Command`], which skips
//! the words it does not know, as the UCI description asks, and checks neither FENs nor moves.

use std::time::Duration;

/// A command from the GUI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// `uci`: identify and list the options.
    Uci,
    /// `debug on` or `debug off`.
    Debug(bool),
    /// `isready`: answer `readyok`.
    IsReady,
    /// `setoption name <name> [value <value>]`; the name and the value may contain spaces.
    SetOption {
        /// The name of the option.
        name: String,
        /// The value, if any.
        value: Option<String>,
    },
    /// `register …`, which this engine does not need.
    Register,
    /// `ucinewgame`.
    UciNewGame,
    /// `position startpos|fen <fen> [moves …]`.
    Position {
        /// The FEN, or `None` for the start position. A `position` with neither has an empty FEN,
        /// which the engine refuses.
        fen: Option<String>,
        /// The moves to play, in UCI notation as the GUI wrote them.
        moves: Vec<String>,
    },
    /// `go …`.
    Go(GoParams),
    /// `stop`.
    Stop,
    /// `ponderhit`.
    PonderHit,
    /// `quit`.
    Quit,
}

/// The parameters of `go`. A value that is not a number is ignored with its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoParams {
    /// `searchmoves`: the root moves to search.
    pub searchmoves: Vec<String>,
    /// `ponder`.
    pub ponder: bool,
    /// `wtime`, a negative time read as zero.
    pub wtime: Option<Duration>,
    /// `btime`, a negative time read as zero.
    pub btime: Option<Duration>,
    /// `winc`.
    pub winc: Option<Duration>,
    /// `binc`.
    pub binc: Option<Duration>,
    /// `movestogo`.
    pub movestogo: Option<u32>,
    /// `depth`.
    pub depth: Option<u32>,
    /// `nodes`.
    pub nodes: Option<u64>,
    /// `movetime`.
    pub movetime: Option<Duration>,
    /// `infinite`.
    pub infinite: bool,
}

/// The words that start a command.
const COMMANDS: [&str; 11] = [
    "uci",
    "debug",
    "isready",
    "setoption",
    "register",
    "ucinewgame",
    "position",
    "go",
    "stop",
    "ponderhit",
    "quit",
];

/// The words of `go` that are followed by a value, `searchmoves` aside.
const GO_VALUES: [&str; 8] = [
    "wtime",
    "btime",
    "winc",
    "binc",
    "movestogo",
    "depth",
    "nodes",
    "movetime",
];

/// The command of `line`, after any words before it that are not commands; `None` when no word
/// starts a command.
#[must_use]
pub fn parse(line: &str) -> Option<Command> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let start = words.iter().position(|word| COMMANDS.contains(word))?;
    let (command, rest) = (words[start], &words[start + 1..]);
    Some(match command {
        "uci" => Command::Uci,
        "debug" => Command::Debug(!rest.contains(&"off")),
        "isready" => Command::IsReady,
        "setoption" => set_option(rest)?,
        "register" => Command::Register,
        "ucinewgame" => Command::UciNewGame,
        "position" => position(rest),
        "go" => Command::Go(go(rest)),
        "stop" => Command::Stop,
        "ponderhit" => Command::PonderHit,
        _ => Command::Quit,
    })
}

/// `setoption`: the words after `name` up to `value` are the name, the words after `value` the
/// value; `None` without a name.
fn set_option(words: &[&str]) -> Option<Command> {
    let name_at = words.iter().position(|&word| word == "name")?;
    let after = &words[name_at + 1..];
    let value_at = after.iter().position(|&word| word == "value");
    let name = after[..value_at.unwrap_or(after.len())].join(" ");
    if name.is_empty() {
        return None;
    }
    let value = value_at.map(|at| after[at + 1..].join(" "));
    Some(Command::SetOption { name, value })
}

/// `position`: `startpos` or the words after `fen` up to `moves`, and the words after `moves`.
fn position(words: &[&str]) -> Command {
    let moves_at = words.iter().position(|&word| word == "moves");
    let setup = &words[..moves_at.unwrap_or(words.len())];
    let fen = if setup.contains(&"startpos") {
        None
    } else {
        let fen_at = setup.iter().position(|&word| word == "fen");
        Some(fen_at.map_or_else(String::new, |at| setup[at + 1..].join(" ")))
    };
    let moves = moves_at.map_or_else(Vec::new, |at| {
        words[at + 1..]
            .iter()
            .map(|&word| word.to_owned())
            .collect()
    });
    Command::Position { fen, moves }
}

/// `go`: each known word with its value; `searchmoves` takes the words up to the next known one.
fn go(words: &[&str]) -> GoParams {
    let mut params = GoParams::default();
    let mut index = 0;
    while let Some(&word) = words.get(index) {
        index += 1;
        match word {
            "ponder" => params.ponder = true,
            "infinite" => params.infinite = true,
            "searchmoves" => {
                while let Some(&mv) = words.get(index) {
                    if mv == "ponder" || mv == "infinite" || GO_VALUES.contains(&mv) {
                        break;
                    }
                    params.searchmoves.push(mv.to_owned());
                    index += 1;
                }
            }
            name if GO_VALUES.contains(&name) => {
                let Some(&value) = words.get(index) else {
                    break;
                };
                index += 1;
                set_go_value(&mut params, name, value);
            }
            _ => {}
        }
    }
    params
}

/// Sets the `go` parameter `name` to `value`, unless `value` is not a number of its kind.
fn set_go_value(params: &mut GoParams, name: &str, value: &str) {
    match name {
        "wtime" => params.wtime = clock(value).or(params.wtime),
        "btime" => params.btime = clock(value).or(params.btime),
        "winc" => params.winc = clock(value).or(params.winc),
        "binc" => params.binc = clock(value).or(params.binc),
        "movetime" => params.movetime = clock(value).or(params.movetime),
        "movestogo" => params.movestogo = value.parse().ok().or(params.movestogo),
        "depth" => params.depth = value.parse().ok().or(params.depth),
        _ => params.nodes = value.parse().ok().or(params.nodes),
    }
}

/// A time in milliseconds; some GUIs send a negative time when the clock has run out, which is
/// read as zero.
fn clock(value: &str) -> Option<Duration> {
    let millis: i64 = value.parse().ok()?;
    Some(Duration::from_millis(u64::try_from(millis).unwrap_or(0)))
}

/// `fen` with the two GUI forms ADR 0045 repairs: missing counters, which become `0 1`, or a
/// missing fullmove number, which becomes `1`, and a fullmove number `0`, which becomes `1`.
/// Anything else is returned as it is, for `from_fen` to judge.
#[must_use]
pub fn repair_fen(fen: &str) -> String {
    let mut fields: Vec<&str> = fen.split_whitespace().collect();
    match fields.len() {
        4 => fields.extend(["0", "1"]),
        5 => fields.push("1"),
        6 if fields[5] == "0" => fields[5] = "1",
        _ => return fen.to_owned(),
    }
    fields.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command of `line`, which the test knows to have one.
    fn command(line: &str) -> Command {
        parse(line).unwrap_or_else(|| panic!("{line:?} has no command"))
    }

    /// `ms` milliseconds.
    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// The commands without arguments, with words before them and any whitespace.
    #[test]
    fn simple_commands() {
        let cases = [
            ("uci", Command::Uci),
            ("isready", Command::IsReady),
            ("  ucinewgame\t", Command::UciNewGame),
            ("stop", Command::Stop),
            ("ponderhit", Command::PonderHit),
            ("quit", Command::Quit),
            ("register later", Command::Register),
            ("debug on", Command::Debug(true)),
            ("debug off", Command::Debug(false)),
            ("joho debug on", Command::Debug(true)),
            ("xyz isready now", Command::IsReady),
        ];
        for (line, expected) in cases {
            assert_eq!(command(line), expected, "{line:?}");
        }
        for line in ["", "   ", "hello world", "Uci", "readyok"] {
            assert_eq!(parse(line), None, "{line:?}");
        }
    }

    /// `setoption` names and values may contain spaces; a missing value is `None`, a missing
    /// name no command.
    #[test]
    fn set_option() {
        assert_eq!(
            command("setoption name Hash value 64"),
            Command::SetOption {
                name: "Hash".to_owned(),
                value: Some("64".to_owned())
            }
        );
        assert_eq!(
            command("setoption name Style File value C:/my styles/a.toml"),
            Command::SetOption {
                name: "Style File".to_owned(),
                value: Some("C:/my styles/a.toml".to_owned())
            }
        );
        assert_eq!(
            command("setoption name Clear Hash"),
            Command::SetOption {
                name: "Clear Hash".to_owned(),
                value: None
            }
        );
        assert_eq!(parse("setoption value 3"), None);
        assert_eq!(parse("setoption name value 3"), None);
    }

    /// `position` from the start or a FEN, with or without moves, and without either.
    #[test]
    fn position() {
        assert_eq!(
            command("position startpos"),
            Command::Position {
                fen: None,
                moves: Vec::new()
            }
        );
        assert_eq!(
            command("position startpos moves e2e4 e7e5"),
            Command::Position {
                fen: None,
                moves: vec!["e2e4".to_owned(), "e7e5".to_owned()]
            }
        );
        let fen = "8/8/8/8/8/8/8/K6k w - - 0 1";
        assert_eq!(
            command(&format!("position fen {fen}  moves a1b1")),
            Command::Position {
                fen: Some(fen.to_owned()),
                moves: vec!["a1b1".to_owned()]
            }
        );
        assert_eq!(
            command("position fen 8/8/8/8/8/8/8/K6k   w - -"),
            Command::Position {
                fen: Some("8/8/8/8/8/8/8/K6k w - -".to_owned()),
                moves: Vec::new()
            }
        );
        assert_eq!(
            command("position moves e2e4"),
            Command::Position {
                fen: Some(String::new()),
                moves: vec!["e2e4".to_owned()]
            }
        );
        assert_eq!(
            command("position startpos moves"),
            Command::Position {
                fen: None,
                moves: Vec::new()
            }
        );
    }

    /// Every parameter of `go`, in any order, with unknown words and bad values ignored.
    #[test]
    fn go() {
        let line = "go wtime 300000 btime -20 winc 2000 binc 1000 movestogo 40 depth 7 nodes 5000 \
                    movetime 250 mate 3 ponder infinite";
        let expected = GoParams {
            searchmoves: Vec::new(),
            ponder: true,
            wtime: Some(ms(300_000)),
            btime: Some(Duration::ZERO),
            winc: Some(ms(2_000)),
            binc: Some(ms(1_000)),
            movestogo: Some(40),
            depth: Some(7),
            nodes: Some(5_000),
            movetime: Some(ms(250)),
            infinite: true,
        };
        assert_eq!(command(line), Command::Go(expected));
        assert_eq!(command("go"), Command::Go(GoParams::default()));
        assert_eq!(
            command("go depth x nodes 10 depth"),
            Command::Go(GoParams {
                nodes: Some(10),
                ..GoParams::default()
            })
        );
        assert_eq!(
            command("go searchmoves e2e4 d2d4 depth 2"),
            Command::Go(GoParams {
                searchmoves: vec!["e2e4".to_owned(), "d2d4".to_owned()],
                depth: Some(2),
                ..GoParams::default()
            })
        );
        assert_eq!(
            command("go searchmoves e2e4 ponder infinite"),
            Command::Go(GoParams {
                searchmoves: vec!["e2e4".to_owned()],
                ponder: true,
                infinite: true,
                ..GoParams::default()
            })
        );
        assert_eq!(
            command("go nodes 18446744073709551616 movetime 5"),
            Command::Go(GoParams {
                movetime: Some(ms(5)),
                ..GoParams::default()
            })
        );
    }

    /// The two repaired forms, and every other FEN as it is.
    #[test]
    fn fen_repair() {
        let board = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR";
        assert_eq!(
            repair_fen(&format!("{board} w KQkq -")),
            format!("{board} w KQkq - 0 1")
        );
        assert_eq!(
            repair_fen(&format!("{board} b KQkq - 3")),
            format!("{board} b KQkq - 3 1")
        );
        assert_eq!(
            repair_fen(&format!("{board} w KQkq - 0 0")),
            format!("{board} w KQkq - 0 1")
        );
        for fen in [
            format!("{board} w KQkq - 0 1"),
            format!("{board} w KQkq - 5 12"),
            format!("{board} w"),
            String::new(),
            format!("{board} w KQkq - 0 0 extra"),
        ] {
            assert_eq!(repair_fen(&fen), fen);
        }
    }
}
