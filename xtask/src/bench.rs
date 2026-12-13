//! `cargo xtask bench`: the regression bench of `beast-search` in a release build. Its last line,
//! `bench: <total> nodes`, is the fingerprint of the search (ADR 0040, ADR 0042); the command
//! fails when it differs from the total kept in `crates/beast-search/bench.txt` (ADR 0050).

use std::path::Path;

use anyhow::{Context, Result, bail};

/// The file of the expected fingerprint, relative to the workspace root.
const EXPECTED: &str = "crates/beast-search/bench.txt";

pub fn run(root: &Path) -> Result<()> {
    let output = crate::verify::cargo_stdout(
        root,
        &[
            "run",
            "--package",
            "beast-search",
            "--release",
            "--locked",
            "--example",
            "bench",
        ],
    )?;
    print!("{output}");
    let actual =
        fingerprint(&output).context("the bench printed no `bench: <total> nodes` line")?;
    let path = root.join(EXPECTED);
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    compare(actual, &text)?;
    println!("bench: the fingerprint matches {EXPECTED}");
    Ok(())
}

/// The node total of the last `bench: <total> nodes` line of `output`.
fn fingerprint(output: &str) -> Option<u64> {
    output.lines().rev().find_map(|line| {
        line.trim()
            .strip_prefix("bench: ")?
            .strip_suffix(" nodes")?
            .parse()
            .ok()
    })
}

/// Checks the total `actual` against the expected file `text`, one number.
fn compare(actual: u64, text: &str) -> Result<()> {
    let expected: u64 = text
        .trim()
        .parse()
        .with_context(|| format!("{EXPECTED} does not hold one number: {text:?}"))?;
    if actual != expected {
        bail!(
            "the bench visited {actual} nodes, but {EXPECTED} expects {expected}; a refactoring must \
             not change the search, and a change meant to alter play writes {actual} to {EXPECTED} \
             and names `Bench: {actual}` in its commit message (ADR 0050)"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The total of the last fingerprint line, and none without one.
    #[test]
    fn reads_the_fingerprint() {
        let output = "pos 1: 100 nodes\nbench: 12 nodes\nbench: 1975998 nodes\n";
        assert_eq!(fingerprint(output), Some(1_975_998));
        assert_eq!(fingerprint("bench: many nodes\n"), None);
        assert_eq!(fingerprint("nothing\n"), None);
        assert_eq!(fingerprint("bench: 7 nodes"), Some(7));
    }

    /// The comparison passes on the expected total and fails, naming both numbers, otherwise.
    #[test]
    fn compares_with_the_file() {
        assert!(compare(1_975_998, "1975998\n").is_ok());
        let Err(error) = compare(1_975_999, "1975998\n") else {
            panic!("a different total passes");
        };
        let message = format!("{error:#}");
        assert!(
            message.contains("1975999") && message.contains("1975998"),
            "{message}"
        );
        assert!(compare(5, "five\n").is_err());
        assert!(compare(5, "5 6\n").is_err());
    }

    /// The committed file holds one number.
    #[test]
    fn expected_file_holds_a_number() {
        let text = include_str!("../../crates/beast-search/bench.txt");
        assert!(text.trim().parse::<u64>().is_ok(), "{text:?}");
    }
}
