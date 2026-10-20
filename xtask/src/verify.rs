//! `cargo xtask verify`: every project check, stopping at the first failure.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

pub fn run(root: &Path) -> Result<()> {
    cargo(root, &["fmt", "--all", "--check"])?;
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
    cargo(root, &["test", "--workspace", "--all-features", "--locked"])?;
    println!("==> xtask arch");
    crate::arch::run(root)?;
    println!("==> xtask docs");
    crate::docs::run(root)?;
    println!("verify: all checks passed");
    Ok(())
}

/// Runs `cargo` with `args` in `root`. Uses the cargo binary that started
/// xtask, so every step runs on the toolchain pinned in `rust-toolchain.toml`.
fn cargo(root: &Path, args: &[&str]) -> Result<()> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let shown = format!("cargo {}", args.join(" "));
    println!("==> {shown}");
    let status = Command::new(cargo)
        .args(args)
        .current_dir(root)
        .status()
        .with_context(|| format!("failed to start `{shown}`"))?;
    if !status.success() {
        bail!("`{shown}` failed ({status})");
    }
    Ok(())
}
