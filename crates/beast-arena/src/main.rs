//! `beast-arena`, the experimental arena of beast-rs (design doc, section 12; ADR 0060): `plan`
//! reads an experiment and writes its plan and profiles, `run` plays its matches with fastchess,
//! `metrics` replays their games and counts the style metrics, and `stats` computes the Elo and
//! the intervals, draws the charts and writes the report. Every stage works in `target/arena/<name>/` under the current directory.

#![warn(clippy::missing_docs_in_private_items)]

mod experiment;
#[cfg(test)]
mod hand_picked;
mod metrics;
mod pgn;
mod plan;
mod report;
mod run;
mod stats;
mod svg;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};

use crate::experiment::Experiment;
use crate::plan::Plan;

/// The help of the arena.
const USAGE: &str = "\
Usage: beast-arena <command> <experiment.toml> [options]

Commands:
  plan    read the experiment and write its plan and profiles to target/arena/<name>/
  run     play every match of the plan with fastchess (needs FASTCHESS, and STOCKFISH for
          Stockfish opponents)
          --engine <path>  the engine to play, target/release/beast-uci by default
  metrics replay every game of the plan and write games.csv and metrics.csv
  stats   compute the Elo and the metrics with 95% intervals, write stats.csv, the charts
          and report.html";

fn main() -> ExitCode {
    match arena(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("beast-arena: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// A command of the arena with its arguments.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    /// `plan <experiment>`.
    Plan(PathBuf),
    /// `run <experiment> [--engine <path>]`.
    Run(PathBuf, String),
    /// `metrics <experiment>`.
    Metrics(PathBuf),
    /// `stats <experiment>`.
    Stats(PathBuf),
    /// `help`, `-h` or `--help`.
    Help,
}

/// The request of the arguments `args`.
fn parse(args: &[String]) -> Result<Request> {
    let mut args = args.iter().map(String::as_str);
    let command = args.next();
    if matches!(command, Some("help" | "-h" | "--help")) {
        return Ok(Request::Help);
    }
    let experiment = || -> Result<PathBuf> { bail!("missing experiment file\n\n{USAGE}") };
    let request = match command {
        Some("plan") => Request::Plan(args.next().map_or_else(experiment, |p| Ok(p.into()))?),
        Some("metrics") => Request::Metrics(args.next().map_or_else(experiment, |p| Ok(p.into()))?),
        Some("stats") => Request::Stats(args.next().map_or_else(experiment, |p| Ok(p.into()))?),
        Some("run") => {
            let file = args.next().map_or_else(experiment, |p| Ok(p.into()))?;
            let engine = match args.next() {
                Some("--engine") => args
                    .next()
                    .with_context(|| format!("--engine needs a path\n\n{USAGE}"))?
                    .to_owned(),
                Some(other) => bail!("unexpected argument `{other}`\n\n{USAGE}"),
                None => run::default_engine(),
            };
            Request::Run(file, engine)
        }
        Some(other) => bail!("unknown command `{other}`\n\n{USAGE}"),
        None => bail!("missing command\n\n{USAGE}"),
    };
    if let Some(extra) = args.next() {
        bail!("unexpected argument `{extra}`\n\n{USAGE}");
    }
    Ok(request)
}

/// Carries out the arguments `args` in the current directory.
fn arena(args: &[String]) -> Result<()> {
    let cwd = std::env::current_dir().context("no current directory")?;
    match parse(args)? {
        Request::Help => {
            println!("{USAGE}");
            Ok(())
        }
        Request::Plan(file) => plan::run(&cwd, &Experiment::read(&file)?).map(drop),
        Request::Run(file, engine) => {
            let experiment = Experiment::read(&file)?;
            run::run(&cwd, &Plan::read(&cwd, &experiment.name)?, &engine)
        }
        Request::Metrics(file) => {
            let experiment = Experiment::read(&file)?;
            metrics::run(&cwd, &Plan::read(&cwd, &experiment.name)?)
        }
        Request::Stats(file) => {
            let experiment = Experiment::read(&file)?;
            stats::run(&cwd, &Plan::read(&cwd, &experiment.name)?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of `line`.
    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// Each command reads its experiment, and `run` its engine.
    #[test]
    fn requests() {
        assert_eq!(
            parse(&args("plan e1.toml")).ok(),
            Some(Request::Plan("e1.toml".into()))
        );
        assert_eq!(
            parse(&args("run e1.toml")).ok(),
            Some(Request::Run("e1.toml".into(), run::default_engine()))
        );
        assert_eq!(
            parse(&args("run e1.toml --engine bin/beast")).ok(),
            Some(Request::Run("e1.toml".into(), "bin/beast".to_owned()))
        );
        assert_eq!(
            parse(&args("metrics e2.toml")).ok(),
            Some(Request::Metrics("e2.toml".into()))
        );
        assert_eq!(
            parse(&args("stats e3.toml")).ok(),
            Some(Request::Stats("e3.toml".into()))
        );
        for help in ["help", "-h", "--help"] {
            assert_eq!(parse(&args(help)).ok(), Some(Request::Help));
        }
    }

    /// Missing, unknown and extra arguments are refused with the problem and the help.
    #[test]
    fn refused_requests() {
        for (line, problem) in [
            ("", "missing command"),
            ("play e1.toml", "unknown command `play`"),
            ("plan", "missing experiment"),
            ("plan e1.toml e2.toml", "unexpected argument `e2.toml`"),
            ("metrics", "missing experiment"),
            ("stats", "missing experiment"),
            ("stats e1.toml e2.toml", "unexpected argument `e2.toml`"),
            (
                "metrics e1.toml --engine x",
                "unexpected argument `--engine`",
            ),
            ("run e1.toml --engine", "--engine needs a path"),
            ("run e1.toml --fast", "unexpected argument `--fast`"),
            ("run e1.toml --engine a b", "unexpected argument `b`"),
        ] {
            let Err(error) = parse(&args(line)) else {
                panic!("`{line}` is accepted");
            };
            let message = error.to_string();
            assert!(message.contains(problem), "{line}: {message}");
            assert!(message.contains("Usage: beast-arena"), "{line}");
        }
    }
}
