//! `cargo xtask arch`: the workspace crates, the dependencies between them and
//! their types must match the table in `ARCHITECTURE.md` exactly, in both
//! directions.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use cargo_metadata::{MetadataCommand, Package, Target};

/// One crate as the table allows it or as the workspace has it.
#[derive(Debug, PartialEq, Eq)]
struct CrateInfo {
    /// Names of the workspace crates it depends on.
    deps: BTreeSet<String>,
    /// One of [`KINDS`].
    kind: String,
}

/// Crate name -> its dependencies and type.
type Crates = BTreeMap<String, CrateInfo>;

const TABLE_HEADER: [&str; 3] = ["Crate", "Allowed dependencies", "Type"];
const KINDS: [&str; 3] = ["lib", "bin", "lib + bin"];

pub fn run(root: &Path) -> Result<()> {
    let path = root.join("ARCHITECTURE.md");
    let markdown = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let allowed = parse_table(&markdown).context("ARCHITECTURE.md")?;
    let actual = workspace_crates(root)?;
    let violations = compare(&allowed, &actual);
    if !violations.is_empty() {
        bail!(
            "workspace differs from ARCHITECTURE.md:\n  - {}",
            violations.join("\n  - ")
        );
    }
    println!("arch: workspace crates match ARCHITECTURE.md");
    Ok(())
}

/// Every workspace member with its dependencies on other members, of any
/// kind, and its type.
fn workspace_crates(root: &Path) -> Result<Crates> {
    let metadata = MetadataCommand::new()
        .manifest_path(root.join("Cargo.toml"))
        .no_deps()
        .exec()
        .context("`cargo metadata` failed")?;
    let packages = metadata.workspace_packages();
    let members: BTreeSet<&str> = packages.iter().map(|p| p.name.as_str()).collect();
    let crates = packages
        .iter()
        .map(|package| {
            let deps = package
                .dependencies
                .iter()
                .filter(|dep| dep.path.is_some() && members.contains(dep.name.as_str()))
                .map(|dep| dep.name.clone())
                .collect();
            let kind = crate_kind(package).to_owned();
            (package.name.to_string(), CrateInfo { deps, kind })
        })
        .collect();
    Ok(crates)
}

fn crate_kind(package: &Package) -> &'static str {
    let lib = package.targets.iter().any(|t| {
        t.is_lib()
            || t.is_rlib()
            || t.is_dylib()
            || t.is_cdylib()
            || t.is_staticlib()
            || t.is_proc_macro()
    });
    let bin = package.targets.iter().any(Target::is_bin);
    match (lib, bin) {
        (true, true) => "lib + bin",
        (true, false) => "lib",
        (false, true) => "bin",
        (false, false) => "neither lib nor bin",
    }
}

/// Parses the `| Crate | Allowed dependencies | Type |` table. Crate names are
/// code spans; text outside them (such as "(trait only)") is ignored, and a
/// cell without dependencies must read `—`.
fn parse_table(markdown: &str) -> Result<Crates> {
    let mut lines = markdown
        .lines()
        .map(str::trim)
        .skip_while(|line| cells(line) != TABLE_HEADER);
    ensure!(
        lines.next().is_some(),
        "no table with header `| {} |`",
        TABLE_HEADER.join(" | ")
    );
    ensure!(
        lines.next().is_some_and(is_separator),
        "table header is not followed by a separator row"
    );
    let mut crates = Crates::new();
    for row in lines.take_while(|line| line.starts_with('|')) {
        let [crate_cell, deps_cell, kind] = cells(row)[..] else {
            bail!("row `{row}`: expected {} cells", TABLE_HEADER.len());
        };
        let [krate] = &code_spans(crate_cell)[..] else {
            bail!("row `{row}`: the crate cell must hold exactly one code span");
        };
        let deps: BTreeSet<String> = code_spans(deps_cell).into_iter().collect();
        ensure!(
            !deps.is_empty() || deps_cell == "—",
            "row `{row}`: list dependencies as code spans or write `—`"
        );
        ensure!(
            KINDS.contains(&kind),
            "row `{row}`: type must be one of {}",
            KINDS.join(", ")
        );
        let info = CrateInfo {
            deps,
            kind: kind.to_owned(),
        };
        ensure!(
            crates.insert(krate.clone(), info).is_none(),
            "crate `{krate}` is listed twice"
        );
    }
    ensure!(!crates.is_empty(), "the table has no rows");
    Ok(crates)
}

/// Trimmed cells of a `| a | b |` row; empty for anything else.
fn cells(line: &str) -> Vec<&str> {
    line.strip_prefix('|')
        .and_then(|inner| inner.strip_suffix('|'))
        .map(|inner| inner.split('|').map(str::trim).collect())
        .unwrap_or_default()
}

fn is_separator(line: &str) -> bool {
    let cells = cells(line);
    !cells.is_empty()
        && cells
            .iter()
            .all(|cell| !cell.is_empty() && cell.chars().all(|c| matches!(c, '-' | ':')))
}

fn code_spans(cell: &str) -> Vec<String> {
    cell.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

fn compare(allowed: &Crates, actual: &Crates) -> Vec<String> {
    let mut violations = Vec::new();
    for name in actual.keys().filter(|name| !allowed.contains_key(*name)) {
        violations.push(format!(
            "crate `{name}` is in the workspace but not in the table"
        ));
    }
    for name in allowed.keys().filter(|name| !actual.contains_key(*name)) {
        violations.push(format!(
            "crate `{name}` is in the table but not in the workspace"
        ));
    }
    for (name, have) in actual {
        let Some(want) = allowed.get(name) else {
            continue;
        };
        for dep in have.deps.difference(&want.deps) {
            violations.push(format!(
                "`{name}` depends on `{dep}`, which the table does not allow"
            ));
        }
        for dep in want.deps.difference(&have.deps) {
            violations.push(format!(
                "the table lists `{dep}` for `{name}`, but `{name}` does not depend on it"
            ));
        }
        if have.kind != want.kind {
            violations.push(format!(
                "`{name}` is {}, but the table says {}",
                have.kind, want.kind
            ));
        }
    }
    violations
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crates(rows: &[(&str, &[&str], &str)]) -> Crates {
        rows.iter()
            .map(|(name, deps, kind)| {
                let info = CrateInfo {
                    deps: deps.iter().map(|dep| (*dep).to_owned()).collect(),
                    kind: (*kind).to_owned(),
                };
                ((*name).to_owned(), info)
            })
            .collect()
    }

    fn table(rows: &str) -> String {
        format!("| Crate | Allowed dependencies | Type |\n| --- | --- | --- |\n{rows}")
    }

    const DOC: &str = "\
# Architecture

Intro with a `code span` that is not a table.

| Crate | Allowed dependencies | Type |
| --- | --- | --- |
| `core` | — | lib |
| `search` | `core`, `eval` (trait only) | lib |
| `eval` | `core` | lib |
| `uci` | `search` | lib + bin |

Text after the table.
";

    #[test]
    fn parses_table_and_ignores_annotations() {
        let expected = crates(&[
            ("core", &[], "lib"),
            ("search", &["core", "eval"], "lib"),
            ("eval", &["core"], "lib"),
            ("uci", &["search"], "lib + bin"),
        ]);
        assert_eq!(parse_table(DOC).unwrap(), expected);
    }

    #[test]
    fn rejects_missing_table() {
        let err = parse_table("| Crate | Allowed dependencies |\n| --- | --- |\n").unwrap_err();
        assert!(err.to_string().contains("no table"), "{err}");
    }

    #[test]
    fn rejects_duplicate_crate() {
        let err = parse_table(&table("| `a` | — | lib |\n| `a` | — | bin |\n")).unwrap_err();
        assert!(err.to_string().contains("listed twice"), "{err}");
    }

    #[test]
    fn rejects_dependency_cell_without_code_spans() {
        let err = parse_table(&table("| `a` | b | lib |\n")).unwrap_err();
        assert!(err.to_string().contains("code spans"), "{err}");
    }

    #[test]
    fn rejects_crate_cell_without_single_code_span() {
        let err = parse_table(&table("| a | — | lib |\n")).unwrap_err();
        assert!(err.to_string().contains("exactly one code span"), "{err}");
    }

    #[test]
    fn rejects_unknown_type() {
        let err = parse_table(&table("| `a` | — | library |\n")).unwrap_err();
        assert!(err.to_string().contains("type must be one of"), "{err}");
    }

    #[test]
    fn identical_crates_have_no_violations() {
        let c = crates(&[("a", &[], "lib"), ("b", &["a"], "bin")]);
        assert_eq!(compare(&c, &c), Vec::<String>::new());
    }

    #[test]
    fn reports_unlisted_dependency() {
        let allowed = crates(&[("a", &[], "lib"), ("b", &[], "bin")]);
        let actual = crates(&[("a", &[], "lib"), ("b", &["a"], "bin")]);
        assert_eq!(
            compare(&allowed, &actual),
            ["`b` depends on `a`, which the table does not allow"]
        );
    }

    #[test]
    fn reports_listed_but_missing_dependency() {
        let allowed = crates(&[("a", &[], "lib"), ("b", &["a"], "bin")]);
        let actual = crates(&[("a", &[], "lib"), ("b", &[], "bin")]);
        assert_eq!(
            compare(&allowed, &actual),
            ["the table lists `a` for `b`, but `b` does not depend on it"]
        );
    }

    #[test]
    fn reports_crates_missing_on_either_side() {
        let allowed = crates(&[("a", &[], "lib"), ("gone", &[], "lib")]);
        let actual = crates(&[("a", &[], "lib"), ("new", &[], "lib")]);
        assert_eq!(
            compare(&allowed, &actual),
            [
                "crate `new` is in the workspace but not in the table",
                "crate `gone` is in the table but not in the workspace",
            ]
        );
    }

    #[test]
    fn reports_type_mismatch() {
        let allowed = crates(&[("a", &[], "lib + bin")]);
        let actual = crates(&[("a", &[], "lib")]);
        assert_eq!(
            compare(&allowed, &actual),
            ["`a` is lib, but the table says lib + bin"]
        );
    }
}
