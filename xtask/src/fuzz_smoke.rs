//! `cargo xtask fuzz-smoke`: the short fuzz run of ADR 0028. It lints the targets in `fuzz/`, then
//! runs each one from an empty corpus with a fixed libFuzzer seed and a fixed number of runs, so
//! every run of one commit checks the same inputs, and fails if a target crashes.
//!
//! The targets build with the nightly named in `fuzz/rust-toolchain.toml`, through the `rustup`
//! proxy `cargo +<nightly>`; the workspace keeps its stable toolchain. They run with the address
//! sanitizer, the default of `cargo-fuzz`. On Windows that needs the C++ address sanitizer
//! component of Visual Studio: the command finds its runtime library through `vswhere` and puts
//! its directory on `PATH` for the fuzz runs.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};

/// The fuzz targets in `fuzz/fuzz_targets/`.
const TARGETS: [&str; 4] = ["from_fen", "parse_uci_move", "parse_san", "uci_command"];

/// The libFuzzer seed of every target: the ASCII bytes of `beas`.
const SEED: u32 = 0x6265_6173;

/// The number of inputs each target runs.
const RUNS: u32 = 200_000;

/// The version of `cargo-fuzz` that CI installs.
const CARGO_FUZZ: &str = "0.13.2";

/// The address sanitizer runtime that a fuzz target built with MSVC loads when it starts.
const ASAN_RUNTIME: &str = "clang_rt.asan_dynamic-x86_64.dll";

/// The Visual Studio component that holds the address sanitizer of MSVC.
const ASAN_COMPONENT: &str = "Microsoft.VisualStudio.Component.VC.ASAN";

pub fn run(root: &Path) -> Result<()> {
    let manifest = root.join("fuzz").join("rust-toolchain.toml");
    let text = std::fs::read_to_string(&manifest)
        .with_context(|| format!("failed to read {}", manifest.display()))?;
    let toolchain = format!("+{}", channel(&text).context("fuzz/rust-toolchain.toml")?);
    let runtime = if cfg!(windows) {
        Some(asan_runtime_dir()?)
    } else {
        None
    };
    rustup_cargo(root, &[&toolchain, "fuzz", "--version"], None).with_context(|| {
        format!("cargo-fuzz is missing; install it with `cargo install cargo-fuzz --version {CARGO_FUZZ} --locked`")
    })?;
    rustup_cargo(
        root,
        &[
            &toolchain,
            "clippy",
            "--manifest-path",
            "fuzz/Cargo.toml",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
        None,
    )?;
    for target in TARGETS {
        let corpus = root.join("target").join("fuzz-smoke").join(target);
        if corpus.exists() {
            std::fs::remove_dir_all(&corpus)
                .with_context(|| format!("failed to empty {}", corpus.display()))?;
        }
        std::fs::create_dir_all(&corpus)
            .with_context(|| format!("failed to create {}", corpus.display()))?;
        println!("fuzz-smoke: {target} with seed {SEED} and {RUNS} runs");
        let corpus = corpus.to_string_lossy();
        let args = run_args(&toolchain, target, &corpus);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        rustup_cargo(root, &args, runtime.as_deref())
            .context("a target crashed or did not build; libFuzzer printed the input above")?;
    }
    println!("fuzz-smoke: no target crashed");
    Ok(())
}

/// The directory of the address sanitizer runtime of the newest Visual Studio that has the
/// component, found with `vswhere`, which the Visual Studio Installer keeps at a fixed path.
fn asan_runtime_dir() -> Result<PathBuf> {
    let missing = || {
        format!(
            "on Windows, libFuzzer needs the C++ address sanitizer component of Visual Studio \
             ({ASAN_COMPONENT}); the short run is also checked on the Linux runner of CI (ADR 0028)"
        )
    };
    let program_files = std::env::var_os("ProgramFiles(x86)").with_context(missing)?;
    let vswhere = Path::new(&program_files)
        .join("Microsoft Visual Studio")
        .join("Installer")
        .join("vswhere.exe");
    let output = Command::new(&vswhere)
        .args(["-latest", "-products", "*", "-requires", ASAN_COMPONENT])
        .args(["-property", "installationPath"])
        .output()
        .with_context(missing)?;
    let install = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    ensure!(!install.is_empty(), missing());
    let install = PathBuf::from(install);
    let version_file = install
        .join("VC")
        .join("Auxiliary")
        .join("Build")
        .join("Microsoft.VCToolsVersion.default.txt");
    let version = std::fs::read_to_string(&version_file)
        .with_context(|| format!("failed to read {}", version_file.display()))?;
    let dir = runtime_dir(&install, version.trim());
    ensure!(
        dir.join(ASAN_RUNTIME).is_file(),
        "{ASAN_RUNTIME} is not in {}; {}",
        dir.display(),
        missing()
    );
    Ok(dir)
}

/// Where the MSVC tools of `version` in the Visual Studio at `install` keep the 64-bit address
/// sanitizer runtime.
fn runtime_dir(install: &Path, version: &str) -> PathBuf {
    install
        .join("VC")
        .join("Tools")
        .join("MSVC")
        .join(version)
        .join("bin")
        .join("Hostx64")
        .join("x64")
}

/// The `channel` of a `rust-toolchain.toml`.
fn channel(toolchain: &str) -> Result<&str> {
    toolchain
        .lines()
        .filter_map(|line| line.trim().strip_prefix("channel"))
        .find_map(|rest| rest.trim().strip_prefix('='))
        .map(|value| value.trim().trim_matches('"'))
        .filter(|value| !value.is_empty())
        .context("no `channel` in [toolchain]")
}

/// The arguments of `cargo` that run `target` once from the empty `corpus`, with the seed and the
/// number of runs fixed.
fn run_args(toolchain: &str, target: &str, corpus: &str) -> Vec<String> {
    [
        toolchain,
        "fuzz",
        "run",
        "--fuzz-dir",
        "fuzz",
        target,
        corpus,
        "--",
        &format!("-seed={SEED}"),
        &format!("-runs={RUNS}"),
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Runs the `rustup` proxy `cargo` in `root`, so that a `+toolchain` argument selects the
/// toolchain; the variable that pins the toolchain of xtask itself is removed. `path_first`, if
/// given, goes in front of `PATH`.
fn rustup_cargo(root: &Path, args: &[&str], path_first: Option<&Path>) -> Result<()> {
    let shown = format!("cargo {}", args.join(" "));
    println!("==> {shown}");
    let mut command = Command::new("cargo");
    command
        .args(args)
        .current_dir(root)
        .env_remove("RUSTUP_TOOLCHAIN");
    if let Some(dir) = path_first {
        let rest = std::env::var_os("PATH").unwrap_or_default();
        let path = std::env::join_paths(
            std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&rest)),
        )
        .unwrap_or(rest);
        command.env("PATH", path);
    }
    let status = command
        .status()
        .with_context(|| format!("failed to start `{shown}`"))?;
    if !status.success() {
        bail!("`{shown}` failed ({status})");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Reading the nightly of `fuzz/` and the command line of one target.

    use super::*;

    /// The channel is read from its line, with or without spaces around `=`.
    #[test]
    fn reads_the_channel() {
        let toolchain =
            "# comment\n[toolchain]\nchannel = \"nightly-2026-12-01\"\nprofile = \"minimal\"\n";
        assert_eq!(channel(toolchain).ok(), Some("nightly-2026-12-01"));
        assert_eq!(channel("channel=\"1.99.1\"").ok(), Some("1.99.1"));
        assert!(channel("[toolchain]\nprofile = \"minimal\"\n").is_err());
        assert!(channel("channel = \"\"").is_err());
    }

    /// The toolchain of `fuzz/` exists: its channel is a nightly of a fixed date.
    #[test]
    fn fuzz_toolchain_is_a_dated_nightly() {
        let text = include_str!("../../fuzz/rust-toolchain.toml");
        let channel = channel(text).unwrap_or_default();
        let date = channel.strip_prefix("nightly-").unwrap_or_default();
        assert_eq!(date.len(), "2026-12-01".len(), "{channel}");
        assert!(
            date.split('-')
                .all(|part| part.chars().all(|c| c.is_ascii_digit()))
        );
    }

    /// One target runs from its corpus with the fixed seed and number of runs.
    #[test]
    fn command_line_of_a_target() {
        assert_eq!(
            run_args(
                "+nightly-2026-12-01",
                "parse_san",
                "target/fuzz-smoke/parse_san"
            ),
            [
                "+nightly-2026-12-01",
                "fuzz",
                "run",
                "--fuzz-dir",
                "fuzz",
                "parse_san",
                "target/fuzz-smoke/parse_san",
                "--",
                "-seed=1650811251",
                "-runs=200000",
            ]
        );
    }

    /// The runtime directory follows the layout of the MSVC tools in a Visual Studio install.
    #[test]
    fn runtime_dir_of_an_install() {
        let dir = runtime_dir(Path::new("VS"), "14.44.35207");
        let parts: Vec<_> = dir
            .iter()
            .map(|part| part.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            parts,
            [
                "VS",
                "VC",
                "Tools",
                "MSVC",
                "14.44.35207",
                "bin",
                "Hostx64",
                "x64"
            ]
        );
    }

    /// Every target named here has a source file in `fuzz/fuzz_targets/`.
    #[test]
    fn targets_exist() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fuzz/fuzz_targets");
        for target in TARGETS {
            assert!(dir.join(format!("{target}.rs")).is_file(), "{target}");
        }
    }
}
