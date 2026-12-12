---
status: accepted
date: 2026-12-12
---

# Coverage measurement with cargo-llvm-cov

## Context and Problem Statement

The design doc asks for coverage measurement and sets a target of at least 90% for `beast-core`,
`beast-eval`, `beast-search` and `beast-style`, with the code that `build.rs` generates left out.
It names no tool. The tool decides which compiler and components the project needs and how the
report is produced. How is coverage measured?

No other options were considered: `cargo-llvm-cov` uses the source-based coverage built into
`rustc`, which works on the stable compiler that the workspace pins, and runs it with one cargo
command.

## Decision Drivers

* Coverage runs on the pinned stable compiler, without a second toolchain.
* One command produces the report, locally and in CI.
* The report shows which lines of each file the tests do not reach.

## Considered Options

* `cargo-llvm-cov`

## Decision Outcome

Chosen option: "`cargo-llvm-cov`", because it needs nothing beyond the pinned stable compiler and
one of its components, and it reports coverage per file.

* `rust-toolchain.toml` adds the `llvm-tools` component, which `cargo-llvm-cov` needs.
* `cargo xtask coverage` runs the tests of `beast-core` under `cargo-llvm-cov`, prints the line
  and region coverage of each file, and writes an HTML report under `target/`. If the tool is
  missing, it fails with the command that installs it. It sets no threshold yet.
* A CI job installs `cargo-llvm-cov` at a fixed version with `cargo install --locked` and runs
  `cargo xtask coverage`. It is not part of `cargo xtask verify`, because the instrumented build is
  a second full build of the crate.
* The 90% target of the design doc becomes a threshold of `cargo xtask coverage` in a later change,
  together with the crates it applies to and the exclusion of the generated code.

### Consequences

* Good, because coverage needs no nightly compiler.
* Good, because the report shows untested lines file by file, which the mutation testing of the
  design doc then refines.
* Neutral, because every developer installs one more rustup component, which `rustup` does on the
  first `cargo` command.
* Bad, because the CI job builds the crate once more.

### Confirmation

`rust-toolchain.toml` lists `llvm-tools`, the CI workflow has the coverage job, and
`cargo xtask coverage` prints the coverage of each file of `beast-core`.
