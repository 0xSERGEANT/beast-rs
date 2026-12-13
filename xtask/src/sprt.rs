//! `cargo xtask sprt <base-ref>`: the SPRT test of ADR 0048. It builds `beast-uci` from
//! `<base-ref>` and from the working copy, lets fastchess play them against each other from the
//! positions of ADR 0049 until the test decides between H0 (0 Elo) and H1 (5 Elo), judges every
//! game like `cargo xtask match`, keeps the PGN and the results in `target/sprt/`, and prints a line
//! for the commit message.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail, ensure};

use crate::openings::SPRT_OPENINGS;
use crate::pgn;
use crate::self_play::{TIME_CONTROL, build_engine, fastchess};

/// The directory of the builds, the games and the results, relative to the workspace root.
const SPRT_DIR: &str = "target/sprt";

/// The most rounds of two games: 20 000 games in all.
const MAX_ROUNDS: u32 = 10_000;

/// The hypotheses and error rates of ADR 0012, in logistic Elo (ADR 0048).
const SPRT: &str = "elo0=0 elo1=5 alpha=0.05 beta=0.05 model=logistic";

/// The command line: the base version and the number of games at a time.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    /// The git revision of the version to test against.
    base: String,
    /// The games played at the same time.
    concurrency: usize,
}

/// The options of `args`, with `default_concurrency` when none is given.
fn parse_options(args: &[String], default_concurrency: usize) -> Result<Options> {
    let mut base = None;
    let mut concurrency = default_concurrency;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--concurrency" {
            let value = args.next().context("`--concurrency` needs a number")?;
            concurrency = value
                .parse()
                .ok()
                .filter(|&n| n > 0)
                .with_context(|| format!("`--concurrency {value}` is not a positive number"))?;
        } else if arg.starts_with('-') {
            bail!("unknown option `{arg}`; usage: cargo xtask sprt <base-ref> [--concurrency N]");
        } else if base.replace(arg.clone()).is_some() {
            bail!("more than one base revision");
        }
    }
    let base = base.context("usage: cargo xtask sprt <base-ref> [--concurrency N]")?;
    Ok(Options { base, concurrency })
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let threads = std::thread::available_parallelism().map_or(2, usize::from);
    let options = parse_options(args, (threads / 2).max(1))?;
    let fastchess = fastchess()?;
    let base_hash = git(
        root,
        &[
            "rev-parse",
            "--verify",
            &format!("{}^{{commit}}", options.base),
        ],
    )?;
    let base_label = git(root, &["rev-parse", "--short=10", &base_hash])?;
    let head = git(root, &["rev-parse", "--short=10", "HEAD"])?;
    let dirty = !git(root, &["status", "--porcelain"])?.is_empty();
    let new_label = if dirty { format!("{head}-dirty") } else { head };
    let label = format!("{base_label}-{new_label}");
    let dir = root.join(SPRT_DIR);
    std::fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;

    let exe = std::env::consts::EXE_SUFFIX;
    let base_engine = format!("{SPRT_DIR}/base{exe}");
    let new_engine = format!("{SPRT_DIR}/new{exe}");
    build_base(root, &base_hash, &root.join(&base_engine))?;
    let built = build_engine(root)?;
    std::fs::copy(root.join(&built), root.join(&new_engine))
        .with_context(|| format!("failed to copy {built}"))?;

    let pgn_path = format!("{SPRT_DIR}/{label}.pgn");
    let summary_path = root.join(format!("{SPRT_DIR}/{label}.txt"));
    for stale in [root.join(&pgn_path), summary_path.clone()] {
        if stale.exists() {
            std::fs::remove_file(&stale)
                .with_context(|| format!("failed to remove {}", stale.display()))?;
        }
    }
    let args = fastchess_args(&new_engine, &base_engine, options.concurrency, &pgn_path);
    println!(
        "==> {} {}",
        PathBuf::from(&fastchess).display(),
        args.join(" ")
    );
    let lines = run_streamed(Command::new(&fastchess).args(&args).current_dir(root))?;

    let outcome = Outcome::read(&lines);
    let commit_line = outcome.commit_line(&base_label);
    let summary = format!(
        "{}\n{}\n\n{commit_line}\n",
        outcome.block.join("\n"),
        outcome.decision_text()
    );
    std::fs::write(&summary_path, &summary)
        .with_context(|| format!("failed to write {}", summary_path.display()))?;

    let text = std::fs::read_to_string(root.join(&pgn_path))
        .with_context(|| format!("failed to read {pgn_path}"))?;
    let games = pgn::parse(&text).with_context(|| format!("failed to read {pgn_path}"))?;
    let failures: Vec<String> = games
        .iter()
        .enumerate()
        .filter_map(|(index, game)| {
            pgn::judge(game)
                .err()
                .map(|error| format!("game {}: {error:#}", index + 1))
        })
        .collect();
    ensure!(
        failures.is_empty(),
        "games break the rules:\n  - {}",
        failures.join("\n  - ")
    );
    println!(
        "sprt: {} games, every move legal, every game ended by the rules",
        games.len()
    );
    println!("sprt: results in {SPRT_DIR}/{label}.txt");
    println!("{commit_line}");
    match outcome.decision {
        Some(Decision::H1) => Ok(()),
        Some(Decision::H0) => bail!("H0 accepted: the change is not committed (ADR 0048)"),
        None => bail!("no decision within {} games (ADR 0048)", 2 * MAX_ROUNDS),
    }
}

/// Builds `beast-uci` of the commit `hash` in a worktree under [`SPRT_DIR`] and copies the
/// executable to `to`; the worktree is removed afterwards.
fn build_base(root: &Path, hash: &str, to: &Path) -> Result<()> {
    let worktree = Worktree::add(root, hash)?;
    ensure!(
        worktree.dir.join("crates/beast-uci/Cargo.toml").is_file(),
        "{hash} has no `beast-uci`, so it cannot play"
    );
    let target = root.join(SPRT_DIR).join("base-target");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    println!("==> cargo build --package beast-uci --release --locked (at {hash})");
    let status = Command::new(cargo)
        .args(["build", "--package", "beast-uci", "--release", "--locked"])
        .env("CARGO_TARGET_DIR", &target)
        .current_dir(&worktree.dir)
        .status()
        .context("failed to start cargo")?;
    ensure!(status.success(), "the build of {hash} failed ({status})");
    let built = target
        .join("release")
        .join(format!("beast-uci{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(&built, to).with_context(|| format!("failed to copy {}", built.display()))?;
    Ok(())
}

/// A detached git worktree, removed when dropped.
struct Worktree {
    /// The workspace root of the repository.
    root: PathBuf,
    /// The directory of the worktree.
    dir: PathBuf,
}

impl Worktree {
    /// A worktree of the commit `hash` in `target/sprt/worktree`, replacing an earlier one.
    fn add(root: &Path, hash: &str) -> Result<Self> {
        let dir = root.join(SPRT_DIR).join("worktree");
        let shown = dir.to_string_lossy().into_owned();
        if dir.exists() {
            let _ = git(root, &["worktree", "remove", "--force", &shown]);
            if dir.exists() {
                std::fs::remove_dir_all(&dir)
                    .with_context(|| format!("failed to remove {shown}"))?;
            }
            git(root, &["worktree", "prune"])?;
        }
        git(root, &["worktree", "add", "--detach", &shown, hash])?;
        Ok(Self {
            root: root.to_path_buf(),
            dir,
        })
    }
}

/// Removes the worktree; a failure leaves it for `git worktree prune`.
impl Drop for Worktree {
    fn drop(&mut self) {
        let shown = self.dir.to_string_lossy().into_owned();
        let _ = git(&self.root, &["worktree", "remove", "--force", &shown]);
    }
}

/// Runs git with `args` in `root` and returns its output, trimmed.
fn git(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .context("failed to start git")?;
    ensure!(
        output.status.success(),
        "`git {}` failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Runs `command`, printing each line of its output as it comes, and returns the lines.
fn run_streamed(command: &mut Command) -> Result<Vec<String>> {
    let mut child = command
        .stdout(Stdio::piped())
        .spawn()
        .context("failed to start fastchess")?;
    let stdout = child.stdout.take().context("no stdout")?;
    let mut lines = Vec::new();
    for line in BufReader::new(stdout).lines() {
        let line = line.context("failed to read the output of fastchess")?;
        println!("{line}");
        lines.push(line);
    }
    let status = child.wait().context("failed to wait for fastchess")?;
    ensure!(status.success(), "fastchess failed ({status})");
    Ok(lines)
}

/// The arguments of fastchess: `new` first, so that its results are those fastchess reports,
/// against `base`, at the time control of `cargo xtask match`, from the positions of ADR 0049 in
/// order with both colors, the SPRT of ADR 0048, the PGN in SAN to `pgn`, and the state fastchess
/// saves next to it. Every path is relative to the workspace root.
fn fastchess_args(new: &str, base: &str, concurrency: usize, pgn: &str) -> Vec<String> {
    let mut args: Vec<String> = [
        "-engine",
        &format!("cmd={new}"),
        "name=new",
        "-engine",
        &format!("cmd={base}"),
        "name=base",
        "-each",
        "proto=uci",
        &format!("tc={TIME_CONTROL}"),
        "-rounds",
        &MAX_ROUNDS.to_string(),
        "-games",
        "2",
        "-repeat",
        "-concurrency",
        &concurrency.to_string(),
        "-openings",
        &format!("file={SPRT_OPENINGS}"),
        "format=epd",
        "order=sequential",
        "-pgnout",
        &format!("file={pgn}"),
        "notation=san",
        "-config",
        &format!("outname={SPRT_DIR}/config.json"),
        "-sprt",
    ]
    .map(str::to_owned)
    .to_vec();
    args.extend(SPRT.split(' ').map(str::to_owned));
    args
}

/// Which hypothesis the test accepted.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Decision {
    /// The change gains nothing.
    H0,
    /// The change gains at least 5 Elo.
    H1,
}

/// What fastchess reported at the end of a test.
#[derive(Debug, Default, PartialEq, Eq)]
struct Outcome {
    /// The last block of results, from its `Results of` line up to its closing rule.
    block: Vec<String>,
    /// The accepted hypothesis, if the test ended with one.
    decision: Option<Decision>,
}

impl Outcome {
    /// The outcome printed in `lines`.
    fn read(lines: &[String]) -> Self {
        let start = lines
            .iter()
            .rposition(|line| line.starts_with("Results of "));
        let block = start.map_or_else(Vec::new, |start| {
            lines[start..]
                .iter()
                .take_while(|line| !line.starts_with("---"))
                .cloned()
                .collect()
        });
        let decision = lines.iter().rev().find_map(|line| {
            if !line.starts_with("SPRT") {
                None
            } else if line.ends_with("H1 was accepted") {
                Some(Decision::H1)
            } else if line.ends_with("H0 was accepted") {
                Some(Decision::H0)
            } else {
                None
            }
        });
        Self { block, decision }
    }

    /// The value after `label` on the line of the block that starts with it.
    fn field(&self, label: &str) -> Option<&str> {
        self.block
            .iter()
            .find_map(|line| line.strip_prefix(label))
            .map(str::trim)
    }

    /// The decision in words.
    fn decision_text(&self) -> &'static str {
        match self.decision {
            Some(Decision::H1) => "H1 accepted",
            Some(Decision::H0) => "H0 accepted",
            None => "no decision",
        }
    }

    /// The line for the commit message: the test, the decision, the log-likelihood ratio with its
    /// bounds, the Elo difference with its interval, and the games.
    fn commit_line(&self, base: &str) -> String {
        // `0.05 (13.2%) (-0.41, 0.41) [0.00, 5.00]`: the ratio, its bounds, and the hypotheses.
        let llr_text = self.field("LLR:");
        let llr = llr_text.map_or("?".to_owned(), |text| {
            let ratio = text.split(' ').next().unwrap_or("?");
            let bounds = text
                .split_once(") (")
                .and_then(|(_, rest)| rest.split_once(')'))
                .map_or("?", |(bounds, _)| bounds);
            format!("{ratio} ({bounds})")
        });
        let hypotheses = llr_text
            .and_then(|text| text.rsplit_once('['))
            .and_then(|(_, rest)| rest.strip_suffix(']'))
            .unwrap_or("?");
        let elo = self
            .field("Elo:")
            .and_then(|text| text.split(',').next())
            .unwrap_or("?");
        let games = self.field("Games:").map_or("? games".to_owned(), |text| {
            let numbers: Vec<&str> = text
                .split(", ")
                .take(4)
                .map(|part| part.rsplit(' ').next().unwrap_or("?"))
                .collect();
            match numbers.as_slice() {
                [games, wins, losses, draws] => {
                    format!("{games} games (+{wins} -{losses} ={draws})")
                }
                _ => "? games".to_owned(),
            }
        });
        format!(
            "SPRT [{hypotheses}] logistic vs {base}: {}, LLR {llr}, Elo {elo}, {games}",
            self.decision_text()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tail of the output of a test that fastchess decided.
    const DECIDED: &str = "\
Started game 3 of 20000 (new vs base)
--------------------------------------------------
Results of new vs base (8+0.08, NULL, 16MB, sprt.epd):
Elo: 12.30 +/- 8.10, nElo: 18.01 +/- 11.86
LOS: 99.86 %, DrawRatio: 41.20 %, PairsRatio: 1.36
Games: 2140, Wins: 712, Losses: 636, Draws: 792, Points: 1108.0 (51.78 %)
Ptnml(0-2): [61, 255, 441, 241, 72], WL/DD Ratio: 3.15
LLR: 2.96 (100.5%) (-2.94, 2.94) [0.00, 5.00]
--------------------------------------------------
SPRT ([0.00, 5.00]) completed - H1 was accepted
Finished match
Total Time: 01:12:03 (hours:minutes:seconds)";

    /// The lines of `text`.
    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    /// The decision, the last block and the commit line of a decided test.
    #[test]
    fn reads_a_decided_test() {
        let outcome = Outcome::read(&lines(DECIDED));
        assert_eq!(outcome.decision, Some(Decision::H1));
        assert_eq!(outcome.block.len(), 6);
        assert_eq!(
            outcome.commit_line("5a459d2e1f"),
            "SPRT [0.00, 5.00] logistic vs 5a459d2e1f: H1 accepted, LLR 2.96 (-2.94, 2.94), \
             Elo 12.30 +/- 8.10, 2140 games (+712 -636 =792)"
        );
        let rejected = DECIDED.replace("H1 was accepted", "H0 was accepted");
        assert_eq!(
            Outcome::read(&lines(&rejected)).decision,
            Some(Decision::H0)
        );
    }

    /// Of several blocks the last one counts; a test without a decision line has none.
    #[test]
    fn last_block_and_no_decision() {
        let earlier = "Results of new vs base (8+0.08, NULL, 16MB, sprt.epd):\nGames: 2, Wins: 1, \
                       Losses: 1, Draws: 0, Points: 1.0 (50.00 %)\n---\n";
        let text = format!(
            "{earlier}{}",
            DECIDED.replace("SPRT ([0.00, 5.00]) completed - H1 was accepted\n", "")
        );
        let outcome = Outcome::read(&lines(&text));
        assert_eq!(outcome.decision, None);
        assert_eq!(
            outcome.field("Games:").map(|g| g.starts_with("2140")),
            Some(true)
        );
        assert!(outcome.commit_line("x").contains("no decision"));
        let empty = Outcome::read(&[]);
        assert_eq!(
            empty.commit_line("x"),
            "SPRT [?] logistic vs x: no decision, LLR ?, Elo ?, ? games"
        );
    }

    /// The new version plays first, against the base, with the SPRT of ADR 0048 and no
    /// adjudication.
    #[test]
    fn arguments_of_fastchess() {
        let args = fastchess_args(
            "target/sprt/new",
            "target/sprt/base",
            8,
            "target/sprt/a-b.pgn",
        )
        .join(" ");
        assert_eq!(
            args,
            "-engine cmd=target/sprt/new name=new -engine cmd=target/sprt/base name=base \
             -each proto=uci tc=8+0.08 -rounds 10000 -games 2 -repeat -concurrency 8 \
             -openings file=xtask/data/sprt.epd format=epd order=sequential \
             -pgnout file=target/sprt/a-b.pgn notation=san -config outname=target/sprt/config.json \
             -sprt elo0=0 elo1=5 alpha=0.05 beta=0.05 model=logistic"
        );
        for option in ["-draw", "-resign", "-maxmoves", "-tb", "-recover", "-quick"] {
            assert!(!args.contains(option), "{option}");
        }
    }

    /// The base revision and the concurrency, in either order; anything else is refused.
    #[test]
    fn command_line() {
        let args = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            parse_options(&args("HEAD~1"), 8).ok(),
            Some(Options {
                base: "HEAD~1".to_owned(),
                concurrency: 8
            })
        );
        assert_eq!(
            parse_options(&args("--concurrency 3 main"), 8).ok(),
            Some(Options {
                base: "main".to_owned(),
                concurrency: 3
            })
        );
        for bad in [
            "",
            "--concurrency 0 main",
            "main --concurrency",
            "main --fast",
            "a b",
            "main --concurrency x",
        ] {
            assert!(
                parse_options(
                    &args(bad)
                        .into_iter()
                        .filter(|a| !a.is_empty())
                        .collect::<Vec<_>>(),
                    8
                )
                .is_err(),
                "{bad:?}"
            );
        }
    }
}
