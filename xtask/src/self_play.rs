//! `cargo xtask match`: the self-play series of ADR 0047. It builds `beast-uci` in release, lets
//! fastchess play it against itself from the openings of `xtask/data/openings.epd`, each with both
//! colors, and judges the PGN with [`crate::pgn`]: every move legal, every game ended by the rules
//! with the result the rules give, every opening played once with each color.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use shakmaty::fen::Epd;
use shakmaty::{CastlingMode, Chess, Position};

use crate::pgn::{self, Game};

/// The environment variable that names the fastchess executable.
const FASTCHESS: &str = "FASTCHESS";

/// The fastchess release the series is run with.
const FASTCHESS_TAG: &str = "v1.8.3-alpha";

/// The openings, relative to the workspace root.
const OPENINGS: &str = "xtask/data/openings.epd";

/// The number of openings in [`OPENINGS`].
const OPENING_COUNT: usize = 10;

/// The directory of the PGN, relative to the workspace root.
const MATCH_DIR: &str = "target/match";

/// The time control of every game: 8 seconds and 0.08 seconds a move.
pub(crate) const TIME_CONTROL: &str = "8+0.08";

/// The number of games played at the same time.
const CONCURRENCY: &str = "2";

pub fn run(root: &Path) -> Result<()> {
    let fastchess = fastchess()?;
    let openings = read_openings(&root.join(OPENINGS), OPENING_COUNT)?;
    let engine = build_engine(root)?;
    let dir = root.join(MATCH_DIR);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .with_context(|| format!("failed to empty {}", dir.display()))?;
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;
    let pgn_path = format!("{MATCH_DIR}/games.pgn");
    let args = fastchess_args(&engine, &pgn_path);
    println!(
        "==> {} {}",
        PathBuf::from(&fastchess).display(),
        args.join(" ")
    );
    let status = Command::new(&fastchess)
        .args(&args)
        .current_dir(root)
        .status()
        .with_context(|| format!("failed to start {}", PathBuf::from(&fastchess).display()))?;
    ensure!(status.success(), "fastchess failed ({status})");
    let text = std::fs::read_to_string(root.join(&pgn_path))
        .with_context(|| format!("failed to read {pgn_path}"))?;
    let games = pgn::parse(&text).with_context(|| format!("failed to read {pgn_path}"))?;
    judge_series(&games, &openings)?;
    println!(
        "match: {} games, every move legal, every game ended by the rules",
        games.len()
    );
    Ok(())
}

/// The arguments of fastchess: two instances of `engine`, each opening with both colors, the
/// time control and concurrency of ADR 0047, no adjudication, the PGN in SAN to `pgn`, and the
/// state fastchess saves for a resumed run next to it rather than in the workspace root. Every
/// path is relative to the workspace root, where fastchess runs, so none holds a space.
fn fastchess_args(engine: &str, pgn: &str) -> Vec<String> {
    let rounds = OPENING_COUNT.to_string();
    [
        "-engine",
        &format!("cmd={engine}"),
        "name=beast-a",
        "-engine",
        &format!("cmd={engine}"),
        "name=beast-b",
        "-each",
        "proto=uci",
        &format!("tc={TIME_CONTROL}"),
        "-rounds",
        &rounds,
        "-games",
        "2",
        "-repeat",
        "-concurrency",
        CONCURRENCY,
        "-openings",
        &format!("file={OPENINGS}"),
        "format=epd",
        "order=sequential",
        "-pgnout",
        &format!("file={pgn}"),
        "notation=san",
        "-config",
        &format!("outname={MATCH_DIR}/config.json"),
    ]
    .map(str::to_owned)
    .to_vec()
}

/// The fastchess executable that `FASTCHESS` names.
pub(crate) fn fastchess() -> Result<std::ffi::OsString> {
    std::env::var_os(FASTCHESS).with_context(|| {
        format!(
            "{FASTCHESS} is not set; build fastchess {FASTCHESS_TAG} and set {FASTCHESS} to its \
             executable, for example:\n  git clone --depth 1 --branch {FASTCHESS_TAG} \
             https://github.com/Disservin/fastchess\n  make -C fastchess -j\n  \
             export {FASTCHESS}=$PWD/fastchess/fastchess"
        )
    })
}

/// Builds `beast-uci` in release and returns the path of the executable, relative to the workspace
/// root.
pub(crate) fn build_engine(root: &Path) -> Result<String> {
    crate::verify::cargo(
        root,
        &["build", "--package", "beast-uci", "--release", "--locked"],
    )?;
    Ok(format!(
        "target/release/beast-uci{}",
        std::env::consts::EXE_SUFFIX
    ))
}

/// The positions of the EPD file at `path`: `count` distinct legal positions with legal moves, each
/// as its EPD.
pub(crate) fn read_openings(path: &Path, count: usize) -> Result<Vec<String>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    parse_openings(&text, count).with_context(|| format!("{}", path.display()))
}

/// The positions of the EPD `text`, which must be `count` distinct legal positions with legal
/// moves, each in the form [`pgn::key`] gives it.
pub(crate) fn parse_openings(text: &str, count: usize) -> Result<Vec<String>> {
    let mut openings = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let epd = line.trim();
        let pos: Chess = Epd::from_ascii(epd.as_bytes())
            .ok()
            .and_then(|epd| epd.into_position(CastlingMode::Standard).ok())
            .with_context(|| format!("line {}: `{epd}` is not a legal position", index + 1))?;
        ensure!(
            pgn::key(&pos) == epd,
            "line {}: `{epd}` is not in the form `{}`",
            index + 1,
            pgn::key(&pos)
        );
        ensure!(
            !pos.legal_moves().is_empty(),
            "line {}: `{epd}` has no legal move",
            index + 1
        );
        ensure!(
            !openings.contains(&epd.to_owned()),
            "line {}: `{epd}` is repeated",
            index + 1
        );
        openings.push(epd.to_owned());
    }
    ensure!(
        openings.len() == count,
        "{} positions instead of {count}",
        openings.len()
    );
    Ok(openings)
}

/// Judges every game and checks that each opening was played twice, once with each engine as
/// White; the error lists every game that fails.
fn judge_series(games: &[Game], openings: &[String]) -> Result<()> {
    let mut failures = Vec::new();
    let mut white_by_opening: HashMap<String, Vec<String>> = HashMap::new();
    for (index, game) in games.iter().enumerate() {
        let name = format!(
            "game {} ({} - {})",
            index + 1,
            game.tag("White").unwrap_or("?"),
            game.tag("Black").unwrap_or("?")
        );
        match pgn::judge(game) {
            Ok((ending, plies)) => println!(
                "{name}: {} by {ending} after {plies} half-moves",
                game.tag("Result").unwrap_or("?")
            ),
            Err(error) => failures.push(format!("{name}: {error:#}")),
        }
        match pgn::start(game) {
            Ok(pos) => white_by_opening
                .entry(pgn::key(&pos))
                .or_default()
                .push(game.tag("White").unwrap_or_default().to_owned()),
            Err(error) => failures.push(format!("{name}: {error:#}")),
        }
    }
    for opening in openings {
        let mut whites = white_by_opening.remove(opening).unwrap_or_default();
        whites.sort();
        if whites != ["beast-a", "beast-b"] {
            failures.push(format!(
                "opening `{opening}`: White in its games was {whites:?}, not each engine once"
            ));
        }
    }
    for opening in white_by_opening.keys() {
        failures.push(format!(
            "a game from `{opening}`, which is not an opening of the series"
        ));
    }
    if !failures.is_empty() {
        bail!("the match failed:\n  - {}", failures.join("\n  - "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The openings file: ten distinct legal positions.
    const FILE: &str = include_str!("../data/openings.epd");

    /// Every opening is the position after the main line of the opening named here, from the
    /// start position, so each is a balanced position of master play.
    #[test]
    fn openings_are_the_named_lines() {
        let lines = [
            ("Italian Game", "e4 e5 Nf3 Nc6 Bc4 Bc5"),
            ("Ruy Lopez", "e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6"),
            ("Sicilian, Najdorf", "e4 c5 Nf3 d6 d4 cxd4 Nxd4 Nf6 Nc3 a6"),
            ("French, Classical", "e4 e6 d4 d5 Nc3 Nf6"),
            ("Caro-Kann, Classical", "e4 c6 d4 d5 Nc3 dxe4 Nxe4 Bf5"),
            ("Queen's Gambit Declined", "d4 d5 c4 e6 Nc3 Nf6 Bg5 Be7"),
            ("Slav", "d4 d5 c4 c6 Nf3 Nf6 Nc3 dxc4"),
            ("King's Indian", "d4 Nf6 c4 g6 Nc3 Bg7 e4 d6"),
            ("Nimzo-Indian", "d4 Nf6 c4 e6 Nc3 Bb4"),
            (
                "English, Reversed Sicilian",
                "c4 e5 Nc3 Nf6 g3 d5 cxd5 Nxd5",
            ),
        ];
        let openings = parse_openings(FILE, OPENING_COUNT).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!(openings.len(), lines.len());
        for ((name, line), epd) in lines.iter().zip(&openings) {
            let game = Game {
                tags: Vec::new(),
                moves: line.split(' ').map(str::to_owned).collect(),
                result: None,
            };
            let mut pos = Chess::default();
            for san in &game.moves {
                let mv = shakmaty::san::SanPlus::from_ascii(san.as_bytes())
                    .ok()
                    .and_then(|san| san.san.to_move(&pos).ok())
                    .unwrap_or_else(|| panic!("{name}: {san}"));
                pos.play_unchecked(mv);
            }
            assert_eq!(&pgn::key(&pos), epd, "{name}");
        }
    }

    /// A file with a bad, terminal, repeated or missing opening, or counters, is refused.
    #[test]
    fn bad_openings_are_refused() {
        let first = FILE.lines().next().unwrap_or_default();
        let cases = [
            FILE.replacen(first, "not a position", 1),
            FILE.replacen(first, "7k/5Q2/6K1/8/8/8/8/8 b - -", 1),
            FILE.replacen(first, &format!("{first} 0 1"), 1),
            FILE.replacen(first, FILE.lines().nth(1).unwrap_or_default(), 1),
            FILE.lines().skip(1).collect::<Vec<_>>().join("\n"),
            format!("{FILE}{first}\n"),
        ];
        for text in cases {
            assert!(parse_openings(&text, OPENING_COUNT).is_err(), "{text}");
        }
    }

    /// The arguments name both engines, the series, the openings and the PGN, and no
    /// adjudication.
    #[test]
    fn arguments_of_fastchess() {
        let args = fastchess_args("target/release/beast-uci", "target/match/games.pgn").join(" ");
        assert_eq!(
            args,
            "-engine cmd=target/release/beast-uci name=beast-a \
             -engine cmd=target/release/beast-uci name=beast-b -each proto=uci tc=8+0.08 \
             -rounds 10 -games 2 -repeat -concurrency 2 \
             -openings file=xtask/data/openings.epd format=epd order=sequential \
             -pgnout file=target/match/games.pgn notation=san \
             -config outname=target/match/config.json"
        );
        for option in ["-draw", "-resign", "-maxmoves", "-tb", "-recover", "-quick"] {
            assert!(!args.contains(option), "{option}");
        }
    }

    /// A game of the series from `opening` with `white` as White, ended by a threefold repetition
    /// of knight moves or cut off after one move.
    fn game(opening: &str, white: &str, finished: bool) -> Game {
        let black = if white == "beast-a" {
            "beast-b"
        } else {
            "beast-a"
        };
        let moves = if finished {
            "Nf3 Nf6 Ng1 Ng8 Nf3 Nf6 Ng1 Ng8"
        } else {
            "Nf3"
        };
        let fen = format!("{opening} 0 1");
        Game {
            tags: vec![
                ("White".to_owned(), white.to_owned()),
                ("Black".to_owned(), black.to_owned()),
                ("Result".to_owned(), "1/2-1/2".to_owned()),
                ("FEN".to_owned(), fen),
            ],
            moves: moves.split(' ').map(str::to_owned).collect(),
            result: None,
        }
    }

    /// A full series passes; a game that fails, a missing color and a foreign opening are each
    /// reported.
    #[test]
    fn judges_the_series() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -";
        let other = "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq -";
        let openings = vec![start.to_owned()];
        let good = [game(start, "beast-a", true), game(start, "beast-b", true)];
        assert!(judge_series(&good, &openings).is_ok());
        let cases: [(Vec<Game>, &str); 4] = [
            (
                vec![game(start, "beast-a", true), game(start, "beast-b", false)],
                "game 2",
            ),
            (
                vec![game(start, "beast-a", true), game(start, "beast-a", true)],
                "each engine once",
            ),
            (vec![game(start, "beast-a", true)], "each engine once"),
            (
                vec![
                    good[0].clone(),
                    good[1].clone(),
                    game(other, "beast-a", false),
                ],
                "not an opening of the series",
            ),
        ];
        for (games, message) in cases {
            let Err(error) = judge_series(&games, &openings) else {
                panic!("accepted: {games:?}");
            };
            assert!(format!("{error:#}").contains(message), "{error:#}");
        }
    }
}
