//! `cargo xtask verify`: every project check, stopping at the first failure.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

pub fn run(root: &Path) -> Result<()> {
    cargo(root, &["fmt", "--all", "--check"])?;
    // `fuzz/` is a workspace of its own (ADR 0028); its formatting needs no nightly.
    cargo(
        root,
        &[
            "fmt",
            "--manifest-path",
            "fuzz/Cargo.toml",
            "--all",
            "--check",
        ],
    )?;
    cargo(
        root,
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    // Without `classical`, `beast-eval` is the `Evaluator` trait alone; this keeps it building.
    cargo(
        root,
        &[
            "clippy",
            "-p",
            "beast-eval",
            "--no-default-features",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    // `beast-search` alone, without the features other crates turn on: it must build with only
    // the `Evaluator` trait of `beast-eval` (ADR 0003).
    cargo(root, &["check", "-p", "beast-search", "--locked"])?;
    cargo(root, &["test", "--workspace", "--all-features", "--locked"])?;
    // The checks of ADR 0021 must hold where `debug_assert!` is off.
    cargo(root, &["test", "-p", "beast-core", "--release", "--locked"])?;
    rustdoc(root)?;
    println!("==> xtask arch");
    crate::arch::run(root)?;
    println!("==> xtask docs");
    crate::docs::run(root)?;
    println!("verify: all checks passed");
    Ok(())
}

/// Builds the documentation of every crate, private items included, with rustdoc warnings such
/// as broken intra-doc links turned into errors.
fn rustdoc(root: &Path) -> Result<()> {
    let args = [
        "doc",
        "--workspace",
        "--no-deps",
        "--document-private-items",
        "--locked",
    ];
    run_cargo(root, &args, Some(("RUSTDOCFLAGS", "-D warnings")))
}

/// Runs `cargo` with `args` in `root`.
pub(crate) fn cargo(root: &Path, args: &[&str]) -> Result<()> {
    run_cargo(root, args, None)
}

/// Runs `cargo` with `args` in `root` and returns what it printed on stdout; stderr goes to the
/// terminal as usual.
pub(crate) fn cargo_stdout(root: &Path, args: &[&str]) -> Result<String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let shown = format!("cargo {}", args.join(" "));
    println!("==> {shown}");
    let output = Command::new(cargo)
        .args(args)
        .current_dir(root)
        .stderr(std::process::Stdio::inherit())
        .output()
        .with_context(|| format!("failed to start `{shown}`"))?;
    if !output.status.success() {
        bail!("`{shown}` failed ({})", output.status);
    }
    String::from_utf8(output.stdout).with_context(|| format!("`{shown}` printed invalid UTF-8"))
}

/// Runs `cargo` with `args` in `root` and one extra environment variable.
pub(crate) fn cargo_with_env(root: &Path, args: &[&str], env: (&str, &str)) -> Result<()> {
    run_cargo(root, args, Some(env))
}

/// Runs `cargo` with `args` in `root`, optionally with one extra environment variable. Uses the
/// cargo binary that started xtask, so every step runs on the toolchain pinned in
/// `rust-toolchain.toml`.
fn run_cargo(root: &Path, args: &[&str], env: Option<(&str, &str)>) -> Result<()> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let shown = match env {
        Some((name, value)) => format!("{name}=\"{value}\" cargo {}", args.join(" ")),
        None => format!("cargo {}", args.join(" ")),
    };
    println!("==> {shown}");
    let mut command = Command::new(cargo);
    command.args(args).current_dir(root);
    if let Some((name, value)) = env {
        command.env(name, value);
    }
    let status = command
        .status()
        .with_context(|| format!("failed to start `{shown}`"))?;
    if !status.success() {
        bail!("`{shown}` failed ({status})");
    }
    Ok(())
}
