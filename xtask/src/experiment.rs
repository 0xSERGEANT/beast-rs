//! `cargo xtask experiment <experiment.toml>`: builds the engine and the arena in release and runs
//! the stages of the arena on one experiment, in order, from the workspace root (ADR 0060).

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, ensure};

/// The stages of the arena that the command runs, in order.
const STAGES: [&str; 4] = ["plan", "run", "metrics", "stats"];

/// Builds `beast-uci` and `beast-arena` in release and runs every stage of `STAGES` on the
/// experiment `file`, relative to the workspace root `root`.
pub(crate) fn run(root: &Path, file: &str) -> Result<()> {
    crate::verify::cargo(
        root,
        &[
            "build",
            "--package",
            "beast-uci",
            "--package",
            "beast-arena",
            "--release",
            "--locked",
        ],
    )?;
    let arena = root.join(format!(
        "target/release/beast-arena{}",
        std::env::consts::EXE_SUFFIX
    ));
    for args in stage_args(file) {
        println!("==> beast-arena {}", args.join(" "));
        let status = Command::new(&arena)
            .args(&args)
            .current_dir(root)
            .status()
            .with_context(|| format!("failed to start {}", arena.display()))?;
        ensure!(
            status.success(),
            "`beast-arena {}` failed ({status})",
            args.join(" ")
        );
    }
    Ok(())
}

/// The arguments of every stage on the experiment `file`.
fn stage_args(file: &str) -> Vec<[String; 2]> {
    STAGES
        .iter()
        .map(|stage| [(*stage).to_owned(), file.to_owned()])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every stage gets the experiment, in the order of the arena.
    #[test]
    fn stages_in_order() {
        let args = stage_args("crates/beast-arena/experiments/e1.toml");
        let shown: Vec<_> = args.iter().map(|a| a.join(" ")).collect();
        assert_eq!(
            shown,
            [
                "plan crates/beast-arena/experiments/e1.toml",
                "run crates/beast-arena/experiments/e1.toml",
                "metrics crates/beast-arena/experiments/e1.toml",
                "stats crates/beast-arena/experiments/e1.toml",
            ]
        );
    }
}
