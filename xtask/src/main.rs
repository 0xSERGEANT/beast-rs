//! Project automation, invoked as `cargo xtask <command>` through the alias in
//! `.cargo/config.toml`.

mod arch;
mod bench;
mod buglab;
mod coverage;
mod docs;
mod experiment;
mod fuzz_smoke;
mod mutants;
mod openings;
mod perft_deep;
mod pgn;
mod proptest_random;
mod self_play;
mod sprt;
mod verify;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};

const USAGE: &str = "\
Usage: cargo xtask <command>

Commands:
  arch        check workspace crates, their dependencies and types against ARCHITECTURE.md
  bench       run the regression bench of beast-search in release and check its node total
  buglab      apply each patch of buglab/ to a clean copy and require a failing test for each
  coverage    print the line and region coverage of beast-core and write an HTML report
  docs        check that docs/ua and docs/en mirror each other and links resolve
  experiment <experiment.toml>
              build the engine and the arena in release and run the stages of the arena on
              the experiment (needs FASTCHESS, and STOCKFISH for Stockfish opponents)
  fuzz-smoke  lint the fuzz targets and run each one briefly with a fixed seed (nightly)
  match       play the self-play series with fastchess and judge every game (needs FASTCHESS)
  mutants [crate...] [--jobs N]
              run cargo-mutants on beast-core and beast-eval (at least 85% killed) and on
              beast-search and beast-style (reported)
  openings    generate the balanced positions of the SPRT tests in xtask/data/sprt.epd
  perft-deep  run the depth 6 perft tests of beast-core in release mode
  proptest-random
              run the tests of beast-core with a new proptest seed, printed first
  sprt <base-ref> [--concurrency N]
              test the working copy against <base-ref> by SPRT with fastchess (needs FASTCHESS)
  verify      run every check: fmt, clippy, test, release test, rustdoc, arch, docs";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str);
    let rest = args.get(1..).unwrap_or_default();
    if command == Some("mutants") {
        return mutants::run(&workspace_root()?, rest);
    }
    if command == Some("sprt") {
        return sprt::run(&workspace_root()?, rest);
    }
    if command == Some("experiment") {
        let [file] = rest else {
            bail!("`experiment` needs one experiment file\n\n{USAGE}");
        };
        return experiment::run(&workspace_root()?, file);
    }
    if let Some(extra) = rest.first() {
        bail!("unexpected argument `{extra}`\n\n{USAGE}");
    }
    match command {
        Some("arch") => arch::run(&workspace_root()?),
        Some("bench") => bench::run(&workspace_root()?),
        Some("buglab") => buglab::run(&workspace_root()?),
        Some("coverage") => coverage::run(&workspace_root()?),
        Some("docs") => docs::run(&workspace_root()?),
        Some("fuzz-smoke") => fuzz_smoke::run(&workspace_root()?),
        Some("match") => self_play::run(&workspace_root()?),
        Some("openings") => openings::run(&workspace_root()?),
        Some("perft-deep") => perft_deep::run(&workspace_root()?),
        Some("proptest-random") => proptest_random::run(&workspace_root()?),
        Some("verify") => verify::run(&workspace_root()?),
        Some("help" | "-h" | "--help") => {
            println!("{USAGE}");
            Ok(())
        }
        Some(other) => bail!("unknown command `{other}`\n\n{USAGE}"),
        None => bail!("missing command\n\n{USAGE}"),
    }
}

/// The workspace root is the parent of the `xtask/` package directory.
fn workspace_root() -> Result<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .context("xtask manifest directory has no parent")
}
