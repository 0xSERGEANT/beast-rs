//! `cargo xtask coverage`: the line and region coverage of `beast-core` with `cargo-llvm-cov`
//! (ADR 0029). It runs the tests of the crate once with coverage instrumentation, prints the
//! coverage of each file, and writes an HTML report to `target/llvm-cov/html/`. It sets no
//! threshold yet.
//!
//! `cargo-llvm-cov` reads the profiles with the `llvm-tools` component that `rust-toolchain.toml`
//! installs, so the stable toolchain of the workspace is enough.

use std::path::Path;

use anyhow::{Context, Result};

use crate::verify::cargo;

/// The version of `cargo-llvm-cov` that CI installs.
const CARGO_LLVM_COV: &str = "0.9.4";

/// The arguments of the three `cargo llvm-cov` steps: run the tests, print the summary of each
/// file, write the HTML report.
const STEPS: [&[&str]; 3] = [
    &[
        "llvm-cov",
        "--no-report",
        "--package",
        "beast-core",
        "--locked",
    ],
    &["llvm-cov", "report", "--package", "beast-core"],
    &["llvm-cov", "report", "--package", "beast-core", "--html"],
];

pub fn run(root: &Path) -> Result<()> {
    cargo(root, &["llvm-cov", "--version"]).with_context(|| {
        format!(
            "cargo-llvm-cov is missing; install it with \
             `cargo install cargo-llvm-cov --version {CARGO_LLVM_COV} --locked`"
        )
    })?;
    cargo(root, &["llvm-cov", "clean", "--workspace"])?;
    for step in STEPS {
        cargo(root, step)?;
    }
    println!("coverage: HTML report in target/llvm-cov/html/index.html");
    Ok(())
}

#[cfg(test)]
mod tests {
    //! The toolchain that coverage needs and the steps it runs.

    use super::*;

    /// The pinned toolchain installs `llvm-tools`, which `cargo-llvm-cov` needs.
    #[test]
    fn toolchain_has_llvm_tools() {
        let toolchain = include_str!("../../rust-toolchain.toml");
        let components = toolchain
            .lines()
            .find_map(|line| line.trim().strip_prefix("components"))
            .unwrap_or_default();
        assert!(components.contains("\"llvm-tools\""), "{components}");
    }

    /// The tests run once, and both reports read the profiles of that run, for `beast-core` only.
    #[test]
    fn steps_cover_beast_core_once() {
        let runs = STEPS
            .iter()
            .filter(|step| !step.contains(&"report"))
            .count();
        assert_eq!(runs, 1);
        assert!(STEPS[0].contains(&"--no-report"));
        for step in STEPS {
            assert_eq!(step[0], "llvm-cov");
            assert!(
                step.windows(2)
                    .any(|pair| pair == ["--package", "beast-core"])
            );
        }
    }
}
