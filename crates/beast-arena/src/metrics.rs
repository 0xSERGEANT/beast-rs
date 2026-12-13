//! `beast-arena metrics`: every game of a plan replayed through `Position`, the style metrics of
//! section 12 counted on the moves of the configuration, and the results as CSV (ADR 0062).

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use beast_core::position::Position;
use beast_core::types::{Color, PieceKind, SquareSet};

use crate::pgn::{self, Game};
use crate::plan::{Match, Plan, directory};

/// The header of `games.csv`, one row per game.
pub(crate) const GAMES_HEADER: &str =
    "match,configuration,opponent,round,color,score,plies,moves,sacrifices,attackers";

/// The header of `metrics.csv`, one row per match.
pub(crate) const METRICS_HEADER: &str = "match,configuration,opponent,games,left_out,\
     sacrifice_rate,king_pressure,decisiveness,length";

/// The threshold of a sacrifice: a move whose exchange loses more than a pawn (ADR 0062).
const SACRIFICE: i32 = -100;

/// The pieces that the king pressure counts, those of the attackers term (ADR 0055).
const ATTACKERS: [PieceKind; 4] = [
    PieceKind::Knight,
    PieceKind::Bishop,
    PieceKind::Rook,
    PieceKind::Queen,
];

/// How a game ended for the configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// It won.
    Win,
    /// It drew.
    Draw,
    /// It lost.
    Loss,
}

impl Outcome {
    /// The outcome of the result `result` for the side `color`; `None` for `*`.
    fn of(result: &str, color: Color) -> Result<Option<Self>> {
        let white = match result {
            "1-0" => Self::Win,
            "0-1" => Self::Loss,
            "1/2-1/2" => return Ok(Some(Self::Draw)),
            "*" => return Ok(None),
            other => bail!("`{other}` is not a result"),
        };
        Ok(Some(match (white, color) {
            (outcome, Color::White) => outcome,
            (Self::Win, Color::Black) => Self::Loss,
            (_, Color::Black) => Self::Win,
        }))
    }

    /// The score in `games.csv`: 1, 0.5 or 0.
    pub(crate) const fn score(self) -> &'static str {
        match self {
            Self::Win => "1",
            Self::Draw => "0.5",
            Self::Loss => "0",
        }
    }
}

/// The counts of one game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    /// The plies played after the FEN.
    pub(crate) plies: u32,
    /// The moves of the configuration.
    pub(crate) moves: u32,
    /// Those of its moves for which `see_ge(mv, -100)` is false.
    pub(crate) sacrifices: u32,
    /// The sum, over its moves, of its knights, bishops, rooks and queens that attack the
    /// enemy king zone after the move.
    pub(crate) attackers: u32,
}

/// One row of `games.csv`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GameRow {
    /// The name of the match.
    pub(crate) match_name: String,
    /// The name of the configuration.
    pub(crate) configuration: String,
    /// The name of the opponent.
    pub(crate) opponent: String,
    /// The `Round` tag, the same for both games of a position.
    pub(crate) round: u32,
    /// The color of the configuration.
    pub(crate) color: Color,
    /// How the game ended for the configuration.
    pub(crate) outcome: Outcome,
    /// The counts of the game.
    pub(crate) counts: Counts,
}

/// One row of `metrics.csv`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MatchRow {
    /// The name of the match.
    pub(crate) match_name: String,
    /// The name of the configuration.
    pub(crate) configuration: String,
    /// The name of the opponent.
    pub(crate) opponent: String,
    /// The games measured.
    pub(crate) games: u32,
    /// The games left out, without a result.
    pub(crate) left_out: u32,
    /// The sacrifices per move of the configuration.
    pub(crate) sacrifice_rate: f64,
    /// The attackers of the enemy king zone per move of the configuration.
    pub(crate) king_pressure: f64,
    /// The share of games won or lost.
    pub(crate) decisiveness: f64,
    /// The plies per game.
    pub(crate) length: f64,
}

/// The counts of the moves `moves` in SAN played from `fen`, the moves of `color` measured.
///
/// # Errors
///
/// When the FEN is not valid, or a move does not parse or is not legal where it is played; the
/// error names the move by its number from 1.
pub(crate) fn replay(fen: &str, moves: &[String], color: Color) -> Result<Counts> {
    let mut position = Position::from_fen(fen).map_err(|error| anyhow::anyhow!("FEN: {error}"))?;
    let mut counts = Counts::default();
    for (index, san) in moves.iter().enumerate() {
        let mv = position
            .parse_san(san)
            .map_err(|error| anyhow::anyhow!("move {}, `{san}`: {error}", index + 1))?;
        let own = position.side_to_move() == color;
        if own && !position.see_ge(mv, SACRIFICE) {
            counts.sacrifices += 1;
        }
        position.make_move(mv);
        counts.plies += 1;
        if own {
            counts.moves += 1;
            counts.attackers += king_attackers(&position, color);
        }
    }
    Ok(counts)
}

/// The knights, bishops, rooks and queens of `color` that attack the king zone of the other side.
fn king_attackers(position: &Position, color: Color) -> u32 {
    let zone = position.king_zone(!color);
    let count = ATTACKERS
        .into_iter()
        .flat_map(|kind| position.pieces(color, kind).iter())
        .filter(|&square| position.attacks_from(square) & zone != SquareSet::EMPTY)
        .count();
    // Invariant: a side has at most 16 pieces.
    u32::try_from(count).expect("at most 16 pieces")
}

/// The row of `game` of the match `game_match`; `None` for a game without a result, which is
/// replayed all the same, so that a broken game is never left out quietly.
///
/// # Errors
///
/// When the game is not between the configuration and the opponent of the match, its `Round`,
/// `Result` or FEN is missing or malformed, or it does not replay.
pub(crate) fn measure(game: &Game, game_match: &Match) -> Result<Option<GameRow>> {
    let white = game.tag("White").context("no `White` tag")?;
    let black = game.tag("Black").context("no `Black` tag")?;
    let (configuration, opponent) = (&game_match.configuration, &game_match.opponent);
    let color = if (white, black) == (configuration, opponent) {
        Color::White
    } else if (black, white) == (configuration, opponent) {
        Color::Black
    } else {
        bail!("the game is {white} against {black}, not {configuration} against {opponent}");
    };
    let start = Position::startpos().to_fen();
    let fen = game.tag("FEN").unwrap_or(&start);
    let counts = replay(fen, &game.moves, color)?;
    let result = game.tag("Result").context("no `Result` tag")?;
    let Some(outcome) = Outcome::of(result, color)? else {
        return Ok(None);
    };
    let round = game.tag("Round").context("no `Round` tag")?;
    let round = round
        .parse()
        .with_context(|| format!("`{round}` is not a round"))?;
    Ok(Some(GameRow {
        match_name: game_match.name.clone(),
        configuration: configuration.clone(),
        opponent: opponent.clone(),
        round,
        color,
        outcome,
        counts,
    }))
}

/// The metrics of the match `game_match` from its game rows `rows` and the `left_out` games.
///
/// # Errors
///
/// When the match has no measured game or its configuration made no move.
pub(crate) fn summarize(game_match: &Match, rows: &[GameRow], left_out: u32) -> Result<MatchRow> {
    ensure!(
        !rows.is_empty(),
        "{} has no game with a result",
        game_match.name
    );
    let sum = |field: fn(&Counts) -> u32| -> f64 {
        rows.iter().map(|row| f64::from(field(&row.counts))).sum()
    };
    let moves = sum(|c| c.moves);
    ensure!(
        moves > 0.0,
        "{} has no move of {}",
        game_match.name,
        game_match.configuration
    );
    let games = u32::try_from(rows.len())?;
    let decisive = rows
        .iter()
        .filter(|row| row.outcome != Outcome::Draw)
        .count();
    let decisive = u32::try_from(decisive)?;
    Ok(MatchRow {
        match_name: game_match.name.clone(),
        configuration: game_match.configuration.clone(),
        opponent: game_match.opponent.clone(),
        games,
        left_out,
        sacrifice_rate: sum(|c| c.sacrifices) / moves,
        king_pressure: sum(|c| c.attackers) / moves,
        decisiveness: f64::from(decisive) / f64::from(games),
        length: sum(|c| c.plies) / f64::from(games),
    })
}

/// The name of `color` in `games.csv`.
pub(crate) const fn color_name(color: Color) -> &'static str {
    match color {
        Color::White => "white",
        Color::Black => "black",
    }
}

/// The game rows of the `games.csv` text `text`, as [`games_csv`] writes them.
///
/// # Errors
///
/// When the header is not [`GAMES_HEADER`] or a row does not have its ten fields; the error
/// names the line.
pub(crate) fn parse_games_csv(text: &str) -> Result<Vec<GameRow>> {
    let mut lines = text.lines();
    ensure!(
        lines.next() == Some(GAMES_HEADER),
        "the first line is not `{GAMES_HEADER}`"
    );
    lines
        .enumerate()
        .map(|(index, line)| parse_game_row(line).with_context(|| format!("line {}", index + 2)))
        .collect()
}

/// The game row of the `games.csv` line `line`.
fn parse_game_row(line: &str) -> Result<GameRow> {
    let fields: Vec<&str> = line.split(',').collect();
    let [
        match_name,
        configuration,
        opponent,
        round,
        color,
        score,
        plies,
        moves,
        sacrifices,
        attackers,
    ] = fields[..]
    else {
        bail!("`{line}` does not have 10 fields");
    };
    let number = |field: &str| -> Result<u32> {
        field
            .parse()
            .with_context(|| format!("`{field}` is not a count"))
    };
    let color = match color {
        "white" => Color::White,
        "black" => Color::Black,
        other => bail!("`{other}` is not a color"),
    };
    let outcome = match score {
        "1" => Outcome::Win,
        "0.5" => Outcome::Draw,
        "0" => Outcome::Loss,
        other => bail!("`{other}` is not a score"),
    };
    Ok(GameRow {
        match_name: match_name.to_owned(),
        configuration: configuration.to_owned(),
        opponent: opponent.to_owned(),
        round: number(round)?,
        color,
        outcome,
        counts: Counts {
            plies: number(plies)?,
            moves: number(moves)?,
            sacrifices: number(sacrifices)?,
            attackers: number(attackers)?,
        },
    })
}

/// `games.csv` of `rows`.
pub(crate) fn games_csv(rows: &[GameRow]) -> String {
    let mut csv = format!("{GAMES_HEADER}\n");
    for row in rows {
        let c = row.counts;
        // Invariant: writing to a `String` cannot fail.
        writeln!(
            csv,
            "{},{},{},{},{},{},{},{},{},{}",
            row.match_name,
            row.configuration,
            row.opponent,
            row.round,
            color_name(row.color),
            row.outcome.score(),
            c.plies,
            c.moves,
            c.sacrifices,
            c.attackers
        )
        .expect("writing to a String");
    }
    csv
}

/// `metrics.csv` of `rows`.
pub(crate) fn metrics_csv(rows: &[MatchRow]) -> String {
    let mut csv = format!("{METRICS_HEADER}\n");
    for row in rows {
        // Invariant: writing to a `String` cannot fail.
        writeln!(
            csv,
            "{},{},{},{},{},{:.6},{:.6},{:.6},{:.6}",
            row.match_name,
            row.configuration,
            row.opponent,
            row.games,
            row.left_out,
            row.sacrifice_rate,
            row.king_pressure,
            row.decisiveness,
            row.length
        )
        .expect("writing to a String");
    }
    csv
}

/// The game rows of the PGN `text` of `game_match` and the number of games left out.
///
/// # Errors
///
/// When the PGN does not read or a game does not measure; the error names the game.
pub(crate) fn measure_pgn(text: &str, game_match: &Match) -> Result<(Vec<GameRow>, u32)> {
    let mut rows = Vec::new();
    let mut left_out = 0;
    for (index, game) in pgn::parse(text)?.iter().enumerate() {
        match measure(game, game_match).with_context(|| format!("game {}", index + 1))? {
            Some(row) => rows.push(row),
            None => left_out += 1,
        }
    }
    Ok((rows, left_out))
}

/// Measures every match of `plan` from the directory `cwd` and writes `games.csv` and
/// `metrics.csv` next to the plan.
///
/// # Errors
///
/// When a PGN cannot be read, as before `run`, or a game or a match does not measure.
pub(crate) fn run(cwd: &Path, plan: &Plan) -> Result<()> {
    let mut games = Vec::new();
    let mut matches = Vec::new();
    for game_match in &plan.matches {
        let path = cwd.join(&game_match.pgn);
        let text = std::fs::read_to_string(&path).with_context(|| {
            format!(
                "failed to read {}; run `beast-arena run` first",
                path.display()
            )
        })?;
        let (rows, left_out) =
            measure_pgn(&text, game_match).with_context(|| format!("{}", path.display()))?;
        let summary = summarize(game_match, &rows, left_out)?;
        println!(
            "metrics: {}: {} games, {} left out, sacrifices {:.4}, king pressure {:.3}, \
             decisive {:.3}, {:.1} plies",
            summary.match_name,
            summary.games,
            summary.left_out,
            summary.sacrifice_rate,
            summary.king_pressure,
            summary.decisiveness,
            summary.length
        );
        games.extend(rows);
        matches.push(summary);
    }
    let directory = cwd.join(directory(&plan.experiment));
    for (name, text) in [
        ("games.csv", games_csv(&games)),
        ("metrics.csv", metrics_csv(&matches)),
    ] {
        let path = directory.join(name);
        std::fs::write(&path, text)
            .with_context(|| format!("failed to write {}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A match of `a` against `b`.
    fn a_vs_b() -> Match {
        Match {
            name: "a-vs-b".to_owned(),
            configuration: "a".to_owned(),
            opponent: "b".to_owned(),
            games: 2,
            profile: "a.toml".to_owned(),
            opponent_profile: Some("b.toml".to_owned()),
            stockfish_elo: None,
            pgn: "a-vs-b.pgn".to_owned(),
        }
    }

    /// The moves of `line`, one word each.
    fn moves(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// The queen White gives away on d5 is its one sacrifice, and it presses the king zone on
    /// d7 before it is taken; Black takes and presses nothing.
    #[test]
    fn queen_given_away() {
        let fen = "4k3/8/4p3/8/8/8/8/3QK3 w - - 0 1";
        let line = moves("Qd5 exd5 Ke2 Ke7");
        let white = replay(fen, &line, Color::White).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!(
            white,
            Counts {
                plies: 4,
                moves: 2,
                sacrifices: 1,
                attackers: 1
            }
        );
        let black = replay(fen, &line, Color::Black).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!(
            black,
            Counts {
                plies: 4,
                moves: 2,
                sacrifices: 0,
                attackers: 0
            }
        );
    }

    /// A pawn left to be taken loses exactly a pawn, which is not yet a sacrifice.
    #[test]
    fn a_pawn_is_not_a_sacrifice() {
        let fen = "4k3/8/3p4/8/8/8/4P3/4K3 w - - 0 1";
        let counts =
            replay(fen, &moves("e4 Kd7 e5 dxe5"), Color::White).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!((counts.moves, counts.sacrifices), (2, 0));
    }

    /// The king pressure counts the zone of the enemy king, never the own one.
    #[test]
    fn pressure_on_the_enemy_king() {
        let fen = "4k3/8/8/8/8/8/8/R3K3 w - - 0 1";
        let counts =
            replay(fen, &moves("Ra7 Kf8 Kd2"), Color::White).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!((counts.moves, counts.attackers), (2, 2));
    }

    /// A move that does not parse or is not legal names its number.
    #[test]
    fn replay_refuses_bad_moves() {
        let start = Position::startpos().to_fen();
        for (line, problem) in [
            ("e4 e5 Ke3", "move 3, `Ke3`"),
            ("e4 e4", "move 2, `e4`"),
            ("e4 z9", "move 2, `z9`"),
        ] {
            let Err(error) = replay(&start, &moves(line), Color::White) else {
                panic!("replayed {line}");
            };
            assert!(format!("{error:#}").contains(problem), "{error:#}");
        }
        let Err(error) = replay("8/8 w - - 0 1", &[], Color::White) else {
            panic!("replayed from a bad FEN");
        };
        assert!(format!("{error:#}").contains("FEN"), "{error:#}");
    }

    /// The game of `white` against `black` with `result`, two plies from the start position.
    fn game(white: &str, black: &str, result: &str) -> Game {
        let text = format!(
            "[Round \"3\"]\n[White \"{white}\"]\n[Black \"{black}\"]\n[Result \"{result}\"]\n\n\
             1. e4 e5 {result}\n"
        );
        let mut games = pgn::parse(&text).unwrap_or_else(|error| panic!("{error:#}"));
        games.remove(0)
    }

    /// The color and the outcome come from the tags, for either side.
    #[test]
    fn color_and_outcome() {
        let game_match = a_vs_b();
        for (white, black, result, color, outcome) in [
            ("a", "b", "1-0", Color::White, Outcome::Win),
            ("a", "b", "0-1", Color::White, Outcome::Loss),
            ("b", "a", "1-0", Color::Black, Outcome::Loss),
            ("b", "a", "0-1", Color::Black, Outcome::Win),
            ("b", "a", "1/2-1/2", Color::Black, Outcome::Draw),
        ] {
            let row = measure(&game(white, black, result), &game_match)
                .unwrap_or_else(|error| panic!("{error:#}"));
            let Some(row) = row else {
                panic!("{result} left out");
            };
            assert_eq!((row.color, row.outcome, row.round), (color, outcome, 3));
            assert_eq!((row.counts.plies, row.counts.moves), (2, 1));
        }
        let unfinished = measure(&game("a", "b", "*"), &game_match);
        assert_eq!(unfinished.ok(), Some(None));
    }

    /// A game between other engines, or with a bad round, is refused.
    #[test]
    fn refused_rows() {
        let game_match = a_vs_b();
        for (game, problem) in [
            (game("a", "c", "1-0"), "not a against b"),
            (game("a", "a", "1-0"), "not a against b"),
            (game("c", "b", "1-0"), "not a against b"),
        ] {
            let Err(error) = measure(&game, &game_match) else {
                panic!("measured {game:?}");
            };
            assert!(format!("{error:#}").contains(problem), "{error:#}");
        }
        let mut bad_round = game("a", "b", "1-0");
        bad_round.tags[0].1 = "3.1".to_owned();
        let Err(error) = measure(&bad_round, &game_match) else {
            panic!("measured round 3.1");
        };
        assert!(format!("{error:#}").contains("not a round"), "{error:#}");
    }

    /// The metrics of a match are ratios over moves and means over games, written to six
    /// decimals.
    #[test]
    fn summary_and_csv() {
        let game_match = a_vs_b();
        let row = |round, outcome, plies, moves, sacrifices, attackers| GameRow {
            match_name: "a-vs-b".to_owned(),
            configuration: "a".to_owned(),
            opponent: "b".to_owned(),
            round,
            color: Color::White,
            outcome,
            counts: Counts {
                plies,
                moves,
                sacrifices,
                attackers,
            },
        };
        let rows = [
            row(1, Outcome::Win, 40, 20, 1, 10),
            row(1, Outcome::Draw, 61, 30, 2, 5),
            row(2, Outcome::Loss, 20, 10, 0, 0),
        ];
        let summary = summarize(&game_match, &rows, 1).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!((summary.games, summary.left_out), (3, 1));
        assert!((summary.sacrifice_rate - 3.0 / 60.0).abs() < 1e-12);
        assert!((summary.king_pressure - 15.0 / 60.0).abs() < 1e-12);
        assert!((summary.decisiveness - 2.0 / 3.0).abs() < 1e-12);
        assert!((summary.length - 121.0 / 3.0).abs() < 1e-12);
        assert_eq!(
            metrics_csv(&[summary]),
            format!("{METRICS_HEADER}\na-vs-b,a,b,3,1,0.050000,0.250000,0.666667,40.333333\n")
        );
        assert_eq!(
            games_csv(&rows[1..2]),
            format!("{GAMES_HEADER}\na-vs-b,a,b,1,white,0.5,61,30,2,5\n")
        );
        let read = parse_games_csv(&games_csv(&rows)).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!(read, rows);
        let Err(error) = summarize(&game_match, &[], 2) else {
            panic!("summarized no games");
        };
        assert!(
            format!("{error:#}").contains("no game with a result"),
            "{error:#}"
        );
        let Err(error) = summarize(&game_match, &[row(1, Outcome::Win, 1, 0, 0, 0)], 0) else {
            panic!("summarized no moves");
        };
        assert!(format!("{error:#}").contains("no move of a"), "{error:#}");
    }

    /// A `games.csv` with a wrong header or a bad field is refused with its line.
    #[test]
    fn refused_games_csv() {
        let row = "a-vs-b,a,b,1,white,0.5,61,30,2,5";
        assert_eq!(
            parse_games_csv(&format!("{GAMES_HEADER}\n")).ok(),
            Some(Vec::new())
        );
        for (text, problem) in [
            (format!("match\n{row}"), "first line"),
            (format!("{GAMES_HEADER}\n{row}\n{row},7"), "line 3"),
            (
                format!("{GAMES_HEADER}\n{}", row.replace("white", "red")),
                "not a color",
            ),
            (
                format!("{GAMES_HEADER}\n{}", row.replace("0.5", "0.25")),
                "not a score",
            ),
            (
                format!("{GAMES_HEADER}\n{}", row.replace(",61,", ",-1,")),
                "not a count",
            ),
            (
                format!("{GAMES_HEADER}\n{}", row.replace(",1,", ",x,")),
                "not a count",
            ),
        ] {
            let Err(error) = parse_games_csv(&text) else {
                panic!("accepted:\n{text}");
            };
            assert!(
                format!("{error:#}").contains(problem),
                "{problem}: {error:#}"
            );
        }
    }

    /// A PGN measures game by game, a game without a result left out, a bad game named.
    #[test]
    fn measure_a_pgn() {
        let game_match = a_vs_b();
        let text = "[Round \"1\"]\n[White \"a\"]\n[Black \"b\"]\n[Result \"1-0\"]\n\n\
            1. e4 e5 1-0\n\n[Round \"1\"]\n[White \"b\"]\n[Black \"a\"]\n[Result \"*\"]\n\n\
            1. d4 *\n";
        let (rows, left_out) = measure_pgn(text, &game_match).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!((rows.len(), left_out), (1, 1));
        let bad = text.replace("1. d4 *", "1. d5 *");
        let Err(error) = measure_pgn(&bad, &game_match) else {
            panic!("measured 1. d5");
        };
        assert!(format!("{error:#}").contains("game 2"), "{error:#}");
    }
}
