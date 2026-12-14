//! `cargo xtask mutants [crate…] [--jobs N]`: mutation testing with `cargo-mutants` (design doc,
//! section 13; ADR 0070). For `beast-core` and `beast-eval` at least 85% of the viable mutants must
//! be caught; for `beast-search` and `beast-style` the share is only reported. Each crate writes
//! its outcomes to `target/mutants/<crate>/mutants.out/`, whose `missed.txt` lists the survivors.
//!
//! A caught mutant made a test fail and a timed-out one made the tests hang, so both count as
//! killed; an unviable mutant does not build and does not count. The mutants that
//! `.cargo/mutants.toml` excludes are classified in `docs/en/results.md` as equivalent or
//! acceptable.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};

/// The version of `cargo-mutants` the counts were taken with.
const CARGO_MUTANTS: &str = "27.1.0";

/// The crates under mutation testing and the least share of killed mutants each must reach, in
/// percent, if any.
const CRATES: [(&str, Option<f64>); 4] = [
    ("beast-core", Some(85.0)),
    ("beast-eval", Some(85.0)),
    ("beast-search", None),
    ("beast-style", None),
];

/// The copies of the tree that `cargo-mutants` builds and tests at once, unless `--jobs` says.
const JOBS: u32 = 6;

/// The counts of one crate from `outcomes.json`.
#[derive(Debug, PartialEq, Eq)]
struct Counts {
    /// Mutants that made a test fail.
    caught: u64,
    /// Mutants that made the tests time out.
    timeout: u64,
    /// Mutants under which every test passed.
    missed: u64,
    /// Mutants that do not build.
    unviable: u64,
}

impl Counts {
    /// The share of killed mutants among the viable ones, in percent; 100 when none is viable.
    fn score(&self) -> f64 {
        let killed = self.caught + self.timeout;
        let viable = killed + self.missed;
        if viable == 0 {
            return 100.0;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "mutant counts are far below 2^52"
        )]
        let ratio = killed as f64 / viable as f64;
        100.0 * ratio
    }
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let (names, jobs) = parse_args(args)?;
    Command::new(env!("CARGO"))
        .args(["mutants", "--version"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .with_context(|| {
            format!(
                "cargo-mutants is missing; install it with \
                 `cargo install cargo-mutants --version {CARGO_MUTANTS} --locked`"
            )
        })?;
    let mut below = Vec::new();
    for (name, threshold) in CRATES {
        if !names.is_empty() && !names.iter().any(|wanted| wanted == name) {
            continue;
        }
        let output = root.join("target/mutants").join(name);
        std::fs::create_dir_all(&output)
            .with_context(|| format!("failed to create {}", output.display()))?;
        let status = Command::new(env!("CARGO"))
            .args(["mutants", "--package", name, "--jobs", &jobs.to_string()])
            .arg("--output")
            .arg(&output)
            .current_dir(root)
            .status()
            .with_context(|| format!("failed to run cargo mutants on {name}"))?;
        // 0: every mutant killed; 2: some missed; 3: some timed out. Anything else is a failure
        // of the run itself, such as tests that fail without a mutant.
        if !matches!(status.code(), Some(0 | 2 | 3)) {
            bail!("cargo mutants on {name} failed ({status})");
        }
        let json = output.join("mutants.out/outcomes.json");
        let text = std::fs::read_to_string(&json)
            .with_context(|| format!("failed to read {}", json.display()))?;
        let counts = counts(&text).with_context(|| format!("invalid {}", json.display()))?;
        let score = counts.score();
        let rule = threshold.map_or_else(
            || "report only".to_owned(),
            |threshold| format!("at least {threshold}%"),
        );
        println!(
            "mutants: {name} {score:.2}% killed ({} caught, {} timed out, {} missed, {} \
             unviable; {rule}); survivors in {}",
            counts.caught,
            counts.timeout,
            counts.missed,
            counts.unviable,
            output.join("mutants.out/missed.txt").display()
        );
        if threshold.is_some_and(|threshold| score < threshold) {
            below.push(format!("{name} {score:.2}%"));
        }
    }
    ensure!(
        below.is_empty(),
        "killed mutants below the threshold: {}",
        below.join(", ")
    );
    Ok(())
}

/// The crates named in `args`, all when none is, and the `--jobs` count.
fn parse_args(args: &[String]) -> Result<(Vec<String>, u32)> {
    let mut names = Vec::new();
    let mut jobs = JOBS;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--jobs" {
            let value = args.next().context("--jobs needs a number")?;
            jobs = value
                .parse()
                .ok()
                .filter(|&jobs| jobs > 0)
                .with_context(|| format!("--jobs needs a number above 0: {value}"))?;
        } else if CRATES.iter().any(|(name, _)| name == arg) {
            names.push(arg.clone());
        } else {
            bail!("unknown argument `{arg}`; give crates of mutation testing and --jobs N");
        }
    }
    Ok((names, jobs))
}

/// The counts of the `outcomes.json` of `cargo-mutants`.
fn counts(json: &str) -> Result<Counts> {
    let outcomes: serde_json::Value = serde_json::from_str(json).context("not JSON")?;
    let count = |key: &str| {
        outcomes[key]
            .as_u64()
            .with_context(|| format!("no count `{key}`"))
    };
    Ok(Counts {
        caught: count("caught")?,
        timeout: count("timeout")?,
        missed: count("missed")?,
        unviable: count("unviable")?,
    })
}

#[cfg(test)]
mod tests {
    //! The thresholds, the arguments and the counts of mutation testing.

    use super::*;

    /// `beast-core` and `beast-eval` need 85%; search and style are only reported.
    #[test]
    fn thresholds_of_section_13() {
        assert_eq!(
            CRATES.map(|(name, threshold)| (name, threshold.is_some())),
            [
                ("beast-core", true),
                ("beast-eval", true),
                ("beast-search", false),
                ("beast-style", false),
            ]
        );
        for (_, threshold) in CRATES {
            assert!(threshold.is_none_or(|t| (t - 85.0).abs() < f64::EPSILON));
        }
    }

    /// Crates and `--jobs` are read, and anything else is refused.
    #[test]
    fn arguments() {
        let args =
            |list: &[&str]| parse_args(&list.iter().map(|&a| a.to_owned()).collect::<Vec<_>>());
        let Ok((names, jobs)) = args(&["beast-eval", "--jobs", "3"]) else {
            panic!("refused");
        };
        assert_eq!((names, jobs), (vec!["beast-eval".to_owned()], 3));
        let Ok((names, jobs)) = args(&[]) else {
            panic!("refused");
        };
        assert_eq!((names.len(), jobs), (0, JOBS));
        for bad in [
            &["beast-uci"][..],
            &["--jobs"],
            &["--jobs", "0"],
            &["--jobs", "x"],
        ] {
            assert!(args(bad).is_err(), "{bad:?}");
        }
    }

    /// The counts come from `outcomes.json`; timed-out mutants count as killed and unviable
    /// ones not at all.
    #[test]
    fn counts_and_score() {
        let json =
            r#"{"total_mutants":24,"caught":15,"timeout":2,"missed":3,"unviable":4,"success":1}"#;
        let Ok(read) = counts(json) else {
            panic!("not read");
        };
        assert_eq!(
            read,
            Counts {
                caught: 15,
                timeout: 2,
                missed: 3,
                unviable: 4
            }
        );
        assert!((read.score() - 85.0).abs() < 1e-9);
        let none = Counts {
            caught: 0,
            timeout: 0,
            missed: 0,
            unviable: 5,
        };
        assert!((none.score() - 100.0).abs() < 1e-9);
        assert!(counts("{}").is_err());
    }
}
