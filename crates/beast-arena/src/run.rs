//! `beast-arena run`: every match of a plan played by fastchess, each position twice with the
//! colors swapped, into the PGN the plan names (ADR 0060, ADR 0061).

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, ensure};

use crate::plan::{Match, Plan};

/// The environment variable that names fastchess, as for `cargo xtask match` (ADR 0047).
pub(crate) const FASTCHESS: &str = "FASTCHESS";

/// The environment variable that names Stockfish.
pub(crate) const STOCKFISH: &str = "STOCKFISH";

/// The engine `run` plays by default: the release build of `beast-uci`.
pub(crate) fn default_engine() -> String {
    format!("target/release/beast-uci{}", std::env::consts::EXE_SUFFIX)
}

/// The arguments of fastchess for `game`: the configuration first, with its profile, against the
/// opponent, the same engine with its profile or Stockfish limited to its `UCI_Elo`; both at the
/// fixed time per move of the plan; the first `games / 2` positions in order, each twice with the
/// colors swapped; the PGN in SAN; and the state fastchess saves next to it. `stockfish` is the
/// command of Stockfish, needed only when the opponent is Stockfish.
///
/// # Errors
///
/// When the opponent is Stockfish and `stockfish` is `None`.
pub(crate) fn fastchess_args(
    plan: &Plan,
    game: &Match,
    engine: &str,
    stockfish: Option<&str>,
) -> Result<Vec<String>> {
    let mut args: Vec<String> = vec![
        "-engine".into(),
        format!("cmd={engine}"),
        format!("name={}", game.configuration),
        format!("option.StyleFile={}", game.profile),
        "-engine".into(),
    ];
    match (&game.opponent_profile, game.stockfish_elo) {
        (Some(profile), _) => args.extend([
            format!("cmd={engine}"),
            format!("name={}", game.opponent),
            format!("option.StyleFile={profile}"),
        ]),
        (None, elo) => {
            let stockfish = stockfish.with_context(|| {
                format!(
                    "{STOCKFISH} is not set; the match {} needs Stockfish",
                    game.name
                )
            })?;
            args.extend([
                format!("cmd={stockfish}"),
                format!("name={}", game.opponent),
                "option.UCI_LimitStrength=true".into(),
                format!("option.UCI_Elo={}", elo.unwrap_or_default()),
                "option.Threads=1".into(),
                "option.Hash=16".into(),
            ]);
        }
    }
    let movetime = plan.movetime_ms;
    args.extend([
        "-each".into(),
        "proto=uci".into(),
        format!("st={}.{:03}", movetime / 1000, movetime % 1000),
        format!("timemargin={}", plan.timemargin_ms),
        "-openings".into(),
        format!("file={}", plan.positions),
        "format=epd".into(),
        "order=sequential".into(),
        "start=1".into(),
        "-rounds".into(),
        (game.games / 2).to_string(),
        "-games".into(),
        "2".into(),
        "-repeat".into(),
        "-concurrency".into(),
        plan.concurrency.to_string(),
        "-srand".into(),
        plan.seed.to_string(),
        "-pgnout".into(),
        format!("file={}", game.pgn),
        "notation=san".into(),
        "-config".into(),
        format!("outname={}", game.pgn.replace(".pgn", ".json")),
    ]);
    Ok(args)
}

/// The number of games in the PGN `text`: its `Round` tags.
pub(crate) fn count_games(text: &str) -> usize {
    text.lines()
        .filter(|line| line.starts_with("[Round "))
        .count()
}

/// Plays every match of `plan` from the directory `cwd` with the engine `engine`, one after
/// another, after removing a PGN an earlier run left, and reports the games each PGN holds.
///
/// # Errors
///
/// When `FASTCHESS` is not set, Stockfish is needed and `STOCKFISH` is not set, the engine does
/// not exist, or fastchess fails or writes no PGN.
pub(crate) fn run(cwd: &Path, plan: &Plan, engine: &str) -> Result<()> {
    let fastchess = std::env::var_os(FASTCHESS).with_context(|| {
        format!(
            "{FASTCHESS} is not set; set it to the fastchess executable, as for `cargo xtask match`"
        )
    })?;
    let stockfish = std::env::var_os(STOCKFISH).map(|value| value.to_string_lossy().into_owned());
    ensure!(
        cwd.join(engine).is_file(),
        "the engine {engine} does not exist; build it with `cargo build --release -p beast-uci`"
    );
    for game in &plan.matches {
        let args = fastchess_args(plan, game, engine, stockfish.as_deref())?;
        let pgn = cwd.join(&game.pgn);
        if pgn.exists() {
            std::fs::remove_file(&pgn)
                .with_context(|| format!("failed to remove {}", pgn.display()))?;
        }
        println!("run: {} ({} games)", game.name, game.games);
        play(&fastchess, cwd, &args)?;
        let text = std::fs::read_to_string(&pgn)
            .with_context(|| format!("fastchess wrote no {}", pgn.display()))?;
        println!(
            "run: {} has {} of {} games",
            game.name,
            count_games(&text),
            game.games
        );
    }
    Ok(())
}

/// Runs fastchess with `args` in `cwd`, its output on the terminal.
fn play(fastchess: &OsString, cwd: &Path, args: &[String]) -> Result<()> {
    let status = Command::new(fastchess)
        .args(args)
        .current_dir(cwd)
        .status()
        .context("failed to start fastchess")?;
    ensure!(status.success(), "fastchess failed ({status})");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::experiment::Experiment;
    use crate::experiment::tests::SMALL;

    /// The plan of the small experiment of the experiment tests.
    fn small() -> Plan {
        let experiment = Experiment::parse(SMALL).unwrap_or_else(|error| panic!("{error:#}"));
        crate::plan::plan(&experiment).0
    }

    /// Against the same engine, both engines get their profile, the time per move and the
    /// positions of the plan.
    #[test]
    fn arguments_against_the_engine() {
        let plan = small();
        let args = fastchess_args(&plan, &plan.matches[0], "target/release/beast-uci", None)
            .unwrap_or_else(|error| panic!("{error:#}"));
        assert_eq!(
            args.join(" "),
            "-engine cmd=target/release/beast-uci name=max \
             option.StyleFile=target/arena/small/profiles/max.toml \
             -engine cmd=target/release/beast-uci name=neutral \
             option.StyleFile=target/arena/small/profiles/neutral.toml \
             -each proto=uci st=0.050 timemargin=100 \
             -openings file=positions.epd format=epd order=sequential start=1 \
             -rounds 2 -games 2 -repeat -concurrency 2 -srand 7 \
             -pgnout file=target/arena/small/max-vs-neutral.pgn notation=san \
             -config outname=target/arena/small/max-vs-neutral.json"
        );
    }

    /// Against Stockfish, the opponent is limited to its level, which needs `STOCKFISH`.
    #[test]
    fn arguments_against_stockfish() {
        let plan = small();
        let game = &plan.matches[1];
        let args = fastchess_args(&plan, game, "beast", Some("/opt/stockfish"))
            .unwrap_or_else(|error| panic!("{error:#}"));
        let opponent: Vec<_> = args[5..11].iter().map(String::as_str).collect();
        assert_eq!(
            opponent,
            [
                "cmd=/opt/stockfish",
                "name=sf",
                "option.UCI_LimitStrength=true",
                "option.UCI_Elo=1500",
                "option.Threads=1",
                "option.Hash=16",
            ]
        );
        assert_eq!(args[11], "-each");
        let Err(error) = fastchess_args(&plan, game, "beast", None) else {
            panic!("Stockfish was not needed");
        };
        assert!(format!("{error:#}").contains(STOCKFISH));
    }

    /// The time per move is written in seconds.
    #[test]
    fn time_per_move() {
        let mut plan = small();
        for (ms, st) in [(50, "st=0.050"), (1, "st=0.001"), (1500, "st=1.500")] {
            plan.movetime_ms = ms;
            let args = fastchess_args(&plan, &plan.matches[0], "e", None)
                .unwrap_or_else(|error| panic!("{error:#}"));
            assert!(args.iter().any(|arg| arg == st), "{ms}: {args:?}");
        }
    }

    /// The games of a PGN are its `Round` tags.
    #[test]
    fn games_of_a_pgn() {
        assert_eq!(count_games(""), 0);
        let text = "[Event \"x\"]\n[Round \"1\"]\n\n1. e4 *\n\n[Round \"1\"]\n1. d4 *\n";
        assert_eq!(count_games(text), 2);
    }

    /// The default engine is the release build of `beast-uci`.
    #[test]
    fn default_engine_is_the_release_build() {
        assert!(default_engine().starts_with("target/release/beast-uci"));
    }
}
