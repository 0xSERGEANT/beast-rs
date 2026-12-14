//! `cargo xtask coverage`: the line coverage of `beast-core`, `beast-eval`, `beast-search` and
//! `beast-style` with `cargo-llvm-cov`, each of which must reach 90% (design doc, section 13;
//! ADR 0029, ADR 0069). It runs the tests of the four crates once with coverage instrumentation,
//! prints the coverage of each file and of each crate, writes an HTML report to
//! `target/llvm-cov/html/`, and fails when a crate is below the threshold. The code that
//! `build.rs` generates into `OUT_DIR`, and `build.rs` itself, are outside the metric.
//!
//! `cargo-llvm-cov` reads the profiles with the `llvm-tools` component that `rust-toolchain.toml`
//! installs, so the stable toolchain of the workspace is enough.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, ensure};

use crate::verify::cargo;

/// The version of `cargo-llvm-cov` that CI installs.
const CARGO_LLVM_COV: &str = "0.9.4";

/// The crates whose line coverage must reach [`THRESHOLD`].
const CRATES: [&str; 4] = ["beast-core", "beast-eval", "beast-search", "beast-style"];

/// The least line coverage of each crate of [`CRATES`], in percent.
const THRESHOLD: f64 = 90.0;

/// The files outside the metric: `build.rs` and what it generates into `OUT_DIR`.
const IGNORED: &str = r"(build\.rs|[/\\]out[/\\])";

pub fn run(root: &Path) -> Result<()> {
    cargo(root, &["llvm-cov", "--version"]).with_context(|| {
        format!(
            "cargo-llvm-cov is missing; install it with \
             `cargo install cargo-llvm-cov --version {CARGO_LLVM_COV} --locked`"
        )
    })?;
    cargo(root, &["llvm-cov", "clean", "--workspace"])?;
    let packages = packages();
    let mut test = vec!["llvm-cov", "--no-report", "--locked"];
    test.extend(packages.iter().map(String::as_str));
    cargo(root, &test)?;
    let mut report = vec!["llvm-cov", "report", "--ignore-filename-regex", IGNORED];
    report.extend(packages.iter().map(String::as_str));
    cargo(root, &report)?;
    let mut html = report.clone();
    html.push("--html");
    cargo(root, &html)?;
    let mut json = report;
    json.extend(["--json", "--summary-only"]);
    let output = Command::new(env!("CARGO"))
        .args(&json)
        .current_dir(root)
        .output()
        .context("failed to run cargo llvm-cov report --json")?;
    ensure!(
        output.status.success(),
        "cargo llvm-cov report --json failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let lines = crate_lines(&String::from_utf8_lossy(&output.stdout))?;
    let mut below = Vec::new();
    for (name, (covered, count)) in CRATES.iter().zip(lines) {
        let percent = percent(covered, count);
        println!("coverage: {name} {percent:.2}% of {count} lines");
        if percent < THRESHOLD {
            below.push(format!("{name} {percent:.2}%"));
        }
    }
    println!("coverage: HTML report in target/llvm-cov/html/index.html");
    ensure!(
        below.is_empty(),
        "line coverage below {THRESHOLD}%: {}",
        below.join(", ")
    );
    Ok(())
}

/// `--package <name>` for every crate of [`CRATES`].
fn packages() -> Vec<String> {
    CRATES
        .iter()
        .flat_map(|name| ["--package".to_owned(), (*name).to_owned()])
        .collect()
}

/// The covered and all lines of each crate of [`CRATES`], in order, summed over the files of the
/// JSON summary of `cargo llvm-cov` that lie under `crates/<name>/`.
fn crate_lines(json: &str) -> Result<[(u64, u64); 4]> {
    let summary: serde_json::Value =
        serde_json::from_str(json).context("the coverage summary is not JSON")?;
    let files = summary["data"][0]["files"]
        .as_array()
        .context("the coverage summary has no files")?;
    let mut lines = [(0, 0); 4];
    for file in files {
        let name = file["filename"]
            .as_str()
            .unwrap_or_default()
            .replace('\\', "/");
        let Some(index) = CRATES
            .iter()
            .position(|krate| name.contains(&format!("crates/{krate}/")))
        else {
            continue;
        };
        let summary = &file["summary"]["lines"];
        lines[index].0 += summary["covered"].as_u64().unwrap_or_default();
        lines[index].1 += summary["count"].as_u64().unwrap_or_default();
    }
    Ok(lines)
}

/// `covered` of `count` in percent; 100 when there is nothing to cover.
fn percent(covered: u64, count: u64) -> f64 {
    if count == 0 {
        return 100.0;
    }
    #[expect(clippy::cast_precision_loss, reason = "line counts are far below 2^52")]
    let ratio = covered as f64 / count as f64;
    100.0 * ratio
}

#[cfg(test)]
mod tests {
    //! The toolchain that coverage needs, the crates it measures and how it sums their lines.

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

    /// The four crates of section 13 are measured, each as a package.
    #[test]
    fn measures_the_four_crates() {
        assert_eq!(
            packages().join(" "),
            "--package beast-core --package beast-eval --package beast-search \
             --package beast-style"
        );
        assert!((THRESHOLD - 90.0).abs() < f64::EPSILON);
    }

    /// The lines of each crate are summed over its files, and other files are skipped.
    #[test]
    fn sums_lines_by_crate() {
        let json = r#"{"data":[{"files":[
            {"filename":"D:\\w\\crates\\beast-core\\src\\a.rs","summary":{"lines":{"count":10,"covered":9}}},
            {"filename":"/w/crates/beast-core/src/b.rs","summary":{"lines":{"count":10,"covered":10}}},
            {"filename":"/w/crates/beast-style/src/c.rs","summary":{"lines":{"count":4,"covered":1}}},
            {"filename":"/w/xtask/src/d.rs","summary":{"lines":{"count":7,"covered":0}}}
        ]}]}"#;
        let lines = crate_lines(json).unwrap_or_else(|error| panic!("{error:#}"));
        assert_eq!(lines, [(19, 20), (0, 0), (0, 0), (1, 4)]);
        assert!((percent(19, 20) - 95.0).abs() < 1e-9);
        assert!((percent(0, 0) - 100.0).abs() < 1e-9);
        assert!(crate_lines("{}").is_err());
    }
}
