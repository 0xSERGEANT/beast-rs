//! `cargo xtask buglab`: applies each patch of `buglab/` in turn to a clean copy of the commit
//! checked out, runs the tests of the crate it changes, and requires every patch to make a test
//! fail (design doc, section 13; ADR 0069). It prints, for each defect, the tests that caught it.
//!
//! The clean copy is a detached git worktree in `target/buglab/tree`, built into its own target
//! directory `target/buglab/target`, so the working copy and its build are never touched.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};

/// The fewest patches the bug-lab holds (design doc, section 13).
const MINIMUM: usize = 25;

/// One patch of `buglab/`: its file, the defect it describes and the crate it changes.
struct Patch {
    /// The file name, as `NN-name.patch`.
    name: String,
    /// The path of the file.
    path: PathBuf,
    /// The `Defect:` line of the patch.
    defect: String,
    /// The crate whose tests run, from the first file the patch changes.
    package: String,
}

pub fn run(root: &Path) -> Result<()> {
    let patches = patches(&root.join("buglab"))?;
    ensure!(
        patches.len() >= MINIMUM,
        "buglab/ holds {} patches, fewer than {MINIMUM}",
        patches.len()
    );
    let work = root.join("target/buglab");
    let tree = work.join("tree");
    // A worktree left by a stopped run is removed first; when there is none, git refuses.
    let _ = git(root, &["worktree", "remove", "--force", &path_arg(&tree)]);
    git(
        root,
        &["worktree", "add", "--detach", &path_arg(&tree), "HEAD"],
    )?;
    let result = run_patches(&tree, &work.join("target"), &patches);
    git(root, &["worktree", "remove", "--force", &path_arg(&tree)])?;
    let survivors = result?;
    ensure!(
        survivors.is_empty(),
        "no test failed under {}",
        survivors.join(", ")
    );
    println!(
        "buglab: every one of the {} patches was caught",
        patches.len()
    );
    Ok(())
}

/// Applies every patch in turn to `tree`, restored before each, and runs its tests; returns the
/// patches that no test caught.
fn run_patches(tree: &Path, target: &Path, patches: &[Patch]) -> Result<Vec<String>> {
    let mut survivors = Vec::new();
    for patch in patches {
        git(tree, &["checkout", "--", "."])?;
        git(tree, &["apply", &path_arg(&patch.path)]).with_context(|| {
            format!(
                "{} no longer applies; update it with the code it changes",
                patch.name
            )
        })?;
        let output = Command::new(env!("CARGO"))
            .args(["test", "--locked", "--package", &patch.package])
            .env("CARGO_TARGET_DIR", target)
            .current_dir(tree)
            .output()
            .with_context(|| format!("failed to run the tests of {}", patch.name))?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let failed = failed_tests(&text);
        if output.status.success() {
            survivors.push(patch.name.clone());
            println!("buglab: {} | {} | not caught", patch.name, patch.defect);
        } else if failed.is_empty() {
            bail!(
                "{} did not reach the tests of {}:\n{text}",
                patch.name,
                patch.package
            );
        } else {
            println!(
                "buglab: {} | {} | {}",
                patch.name,
                patch.defect,
                failed.join(", ")
            );
        }
    }
    git(tree, &["checkout", "--", "."])?;
    Ok(survivors)
}

/// The patches of `dir`, by file name.
fn patches(dir: &Path) -> Result<Vec<Patch>> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("failed to read {}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "patch"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let (defect, package) =
                describe(&text).with_context(|| format!("{name} is not a bug-lab patch"))?;
            Ok(Patch {
                name,
                path,
                defect,
                package,
            })
        })
        .collect()
}

/// The defect and the crate of the patch `text`: its `Defect:` line and the crate of the first
/// file it changes under `crates/`.
fn describe(text: &str) -> Result<(String, String)> {
    let defect = text
        .lines()
        .find_map(|line| line.strip_prefix("Defect: "))
        .context("no `Defect:` line")?;
    let package = text
        .lines()
        .find_map(|line| line.strip_prefix("+++ b/crates/"))
        .and_then(|path| path.split('/').next())
        .context("no file under crates/")?;
    Ok((defect.to_owned(), package.to_owned()))
}

/// The names of the tests that `cargo test` reports as failed in `output`.
fn failed_tests(output: &str) -> Vec<String> {
    let mut failed: Vec<String> = output
        .lines()
        .filter_map(|line| {
            line.strip_prefix("test ")
                .and_then(|rest| rest.strip_suffix(" ... FAILED"))
        })
        .map(str::to_owned)
        .collect();
    failed.sort();
    failed.dedup();
    failed
}

/// `path` as an argument of git, with `/` separators.
fn path_arg(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Runs git with `args` in `dir`, failing with its output when it fails.
fn git(dir: &Path, args: &[&str]) -> Result<()> {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .with_context(|| format!("failed to run git {}", args.join(" ")))?;
    ensure!(
        output.status.success(),
        "git {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    //! The parts of a patch and of the test output that the bug-lab reads.

    use super::*;

    /// A patch names its defect and the crate of its first file.
    #[test]
    fn describes_a_patch() {
        let text = "Defect: The key misses the side.\nBase: e44e92f\n\n\
            diff --git a/crates/beast-core/src/x.rs b/crates/beast-core/src/x.rs\n\
            --- a/crates/beast-core/src/x.rs\n+++ b/crates/beast-core/src/x.rs\n";
        let Ok((defect, package)) = describe(text) else {
            panic!("not described");
        };
        assert_eq!(defect, "The key misses the side.");
        assert_eq!(package, "beast-core");
        assert!(describe("diff --git a/x b/x\n").is_err());
        assert!(describe("Defect: d\n+++ b/xtask/src/main.rs\n").is_err());
    }

    /// The failed tests are read from the lines of `cargo test`, once each.
    #[test]
    fn reads_failed_tests() {
        let output = "test a::ok ... ok\ntest b::bad ... FAILED\ntest a::worse ... FAILED\n\
            failures:\ntest b::bad ... FAILED\n";
        assert_eq!(failed_tests(output), ["a::worse", "b::bad"]);
        assert_eq!(failed_tests("test a ... ok\n"), Vec::<String>::new());
    }

    /// Every patch of `buglab/` is a bug-lab patch on a crate, and there are enough of them.
    #[test]
    fn buglab_holds_enough_patches() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../buglab");
        let patches = patches(&dir).unwrap_or_else(|error| panic!("{error:#}"));
        assert!(patches.len() >= MINIMUM, "{}", patches.len());
        for patch in &patches {
            assert!(patch.package.starts_with("beast-"), "{}", patch.name);
            assert!(!patch.defect.is_empty(), "{}", patch.name);
        }
    }
}
