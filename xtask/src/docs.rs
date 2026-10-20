//! `cargo xtask docs`: `docs/ua/` and `docs/en/` mirror each other, and
//! relative links in Markdown files point to existing files.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use pulldown_cmark::{Event, Options, Parser, Tag};

const SOURCE: &str = "docs/ua";
const TRANSLATION: &str = "docs/en";

pub fn run(root: &Path) -> Result<()> {
    let mut problems = Vec::new();
    check_mirror(root, &mut problems)?;
    for file in markdown_files(root)? {
        check_links(root, &file, &mut problems)?;
    }
    if !problems.is_empty() {
        bail!("documentation problems:\n  - {}", problems.join("\n  - "));
    }
    println!("docs: {SOURCE} and {TRANSLATION} mirror each other, Markdown links resolve");
    Ok(())
}

/// Every file has a counterpart under the same relative path, and Markdown
/// pairs have the same structure.
fn check_mirror(root: &Path, problems: &mut Vec<String>) -> Result<()> {
    let source = relative_files(&root.join(SOURCE))?;
    let translation = relative_files(&root.join(TRANSLATION))?;
    for path in source.difference(&translation) {
        problems.push(format!(
            "{SOURCE}/{path} has no counterpart {TRANSLATION}/{path}"
        ));
    }
    for path in translation.difference(&source) {
        problems.push(format!(
            "{TRANSLATION}/{path} has no counterpart {SOURCE}/{path}"
        ));
    }
    let pairs = source.intersection(&translation);
    for path in pairs.filter(|path| is_markdown(Path::new(path))) {
        let source_structure = Structure::of(&read(&root.join(SOURCE).join(path))?);
        let translation_structure = Structure::of(&read(&root.join(TRANSLATION).join(path))?);
        for difference in source_structure.differences(&translation_structure) {
            problems.push(format!(
                "{SOURCE}/{path} and {TRANSLATION}/{path} differ: {difference}"
            ));
        }
    }
    Ok(())
}

/// Paths of all files under `dir`, relative to it, with `/` separators.
fn relative_files(dir: &Path) -> Result<BTreeSet<String>> {
    let mut files = BTreeSet::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let entries = std::fs::read_dir(&current)
            .with_context(|| format!("failed to list {}", current.display()))?;
        for entry in entries {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(dir)?;
                let parts: Vec<_> = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect();
                files.insert(parts.join("/"));
            }
        }
    }
    Ok(files)
}

/// Markdown files known to git, tracked or new, without ignored ones.
fn markdown_files(root: &Path) -> Result<Vec<PathBuf>> {
    let output = Command::new("git")
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ])
        .args(["--", "*.md"])
        .current_dir(root)
        .output()
        .context("failed to run `git ls-files`")?;
    ensure!(
        output.status.success(),
        "`git ls-files` failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    let list =
        String::from_utf8(output.stdout).context("`git ls-files` printed a non-UTF-8 path")?;
    Ok(list
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(|path| root.join(path))
        // A tracked file deleted from the working tree is still listed.
        .filter(|path| path.is_file())
        .collect())
}

fn check_links(root: &Path, file: &Path, problems: &mut Vec<String>) -> Result<()> {
    let shown = file
        .strip_prefix(root)
        .unwrap_or(file)
        .display()
        .to_string()
        .replace('\\', "/");
    let dir = file.parent().unwrap_or(root);
    for target in link_targets(&read(file)?) {
        let Some(path) = local_path(&target) else {
            continue;
        };
        let resolved = match path.strip_prefix('/') {
            Some(from_root) => root.join(from_root),
            None => dir.join(path),
        };
        if !resolved.exists() {
            problems.push(format!("{shown}: link `{target}` points to a missing file"));
        }
    }
    Ok(())
}

/// Heading counts per level, tables and code blocks of a Markdown document.
#[derive(Debug, Default, PartialEq, Eq)]
struct Structure {
    headings: [usize; 6],
    tables: usize,
    code_blocks: usize,
}

impl Structure {
    fn of(markdown: &str) -> Self {
        let mut structure = Self::default();
        for event in parser(markdown) {
            match event {
                Event::Start(Tag::Heading { level, .. }) => {
                    structure.headings[level as usize - 1] += 1;
                }
                Event::Start(Tag::Table(_)) => structure.tables += 1,
                Event::Start(Tag::CodeBlock(_)) => structure.code_blocks += 1,
                _ => {}
            }
        }
        structure
    }

    /// Human-readable differences, as "source vs translation".
    fn differences(&self, other: &Self) -> Vec<String> {
        let mut differences = Vec::new();
        for (level, (ours, theirs)) in (1..).zip(self.headings.iter().zip(&other.headings)) {
            if ours != theirs {
                differences.push(format!("{ours} vs {theirs} level-{level} headings"));
            }
        }
        if self.tables != other.tables {
            differences.push(format!("{} vs {} tables", self.tables, other.tables));
        }
        if self.code_blocks != other.code_blocks {
            differences.push(format!(
                "{} vs {} code blocks",
                self.code_blocks, other.code_blocks
            ));
        }
        differences
    }
}

/// Destinations of links and images, outside code.
fn link_targets(markdown: &str) -> Vec<String> {
    parser(markdown)
        .filter_map(|event| match event {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                Some(dest_url.into_string())
            }
            _ => None,
        })
        .collect()
}

/// The file part of a relative link; `None` for URLs and in-page anchors.
fn local_path(target: &str) -> Option<&str> {
    let path = target.split(['#', '?']).next().unwrap_or_default();
    (!path.is_empty() && !has_scheme(path)).then_some(path)
}

/// `https:`, `mailto:` and other URI schemes.
fn has_scheme(target: &str) -> bool {
    target.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

/// Tables, and YAML front matter (ADRs) parsed as metadata instead of a
/// thematic break followed by a setext heading.
fn parser(markdown: &str) -> Parser<'_> {
    Parser::new_ext(
        markdown,
        Options::ENABLE_TABLES | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS,
    )
}

fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "md")
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "\
# Title

## Section

Text with a [link](other.md#part) and ![image](img/a.png).

| a | b |
| --- | --- |
| 1 | 2 |

```rust
# not a heading
let link = \"[not a link](missing.md)\";
```

```mermaid
graph TD
```

### Sub

`[not a link](missing.md)` and <https://example.com> and [site](https://rustup.rs).
";

    #[test]
    fn front_matter_is_not_a_heading() {
        let adr = "---\nstatus: accepted\ndate: 2026-10-10\n---\n\n# Title\n";
        let expected = Structure {
            headings: [1, 0, 0, 0, 0, 0],
            ..Structure::default()
        };
        assert_eq!(Structure::of(adr), expected);
    }

    #[test]
    fn counts_structure_outside_code() {
        let expected = Structure {
            headings: [1, 1, 1, 0, 0, 0],
            tables: 1,
            code_blocks: 2,
        };
        assert_eq!(Structure::of(DOC), expected);
    }

    #[test]
    fn reports_each_structural_difference() {
        let source = Structure {
            headings: [1, 3, 0, 0, 0, 0],
            tables: 2,
            code_blocks: 1,
        };
        let translation = Structure {
            headings: [1, 2, 1, 0, 0, 0],
            tables: 2,
            code_blocks: 0,
        };
        assert_eq!(
            source.differences(&translation),
            [
                "3 vs 2 level-2 headings",
                "0 vs 1 level-3 headings",
                "1 vs 0 code blocks",
            ]
        );
    }

    #[test]
    fn same_structure_has_no_differences() {
        let structure = Structure::of(DOC);
        assert_eq!(structure.differences(&structure), Vec::<String>::new());
    }

    #[test]
    fn finds_links_and_images_outside_code() {
        assert_eq!(
            link_targets(DOC),
            [
                "other.md#part",
                "img/a.png",
                "https://example.com",
                "https://rustup.rs"
            ]
        );
    }

    #[test]
    fn keeps_only_local_paths() {
        assert_eq!(local_path("other.md#part"), Some("other.md"));
        assert_eq!(local_path("../LICENSE"), Some("../LICENSE"));
        assert_eq!(local_path("/docs/en/design.md"), Some("/docs/en/design.md"));
        assert_eq!(local_path("#section"), None);
        assert_eq!(local_path("https://rustup.rs"), None);
        assert_eq!(local_path("mailto:someone@example.com"), None);
    }
}
