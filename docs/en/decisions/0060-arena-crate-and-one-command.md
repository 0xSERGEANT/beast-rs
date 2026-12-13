---
status: accepted
date: 2026-12-14
---

# Arena crate and one command per experiment

## Context and Problem Statement

Section 12 of the design doc makes `beast-arena` a binary crate that depends on `beast-engine` and
the public API of `beast-core`, with four stages: `plan`, `run`, `metrics` and `stats`. It does not
say how the stages hand their results to each other, where the results go, where fastchess and the
engine come from, how the arena reaches `StyleProfile`, which `beast-engine` does not export, or
how an experiment is reproduced with one command. How is the arena put together and started?

## Decision Drivers

* The dependencies are those of section 12, so the arena plays and measures by the rules of the
  engine.
* Each stage can be repeated on its own, from the files of the stage before.
* One command reproduces an experiment from a clean checkout.

## Considered Options

* `beast-engine` re-exports the style types, and `cargo xtask experiment` runs the four stages
* `beast-arena` depends on `beast-style` directly
* A fifth subcommand, `all`, in `beast-arena`

## Decision Outcome

Chosen option: "`beast-engine` re-exports the style types, and `cargo xtask experiment` runs the
four stages", because it keeps the dependencies and the stages exactly as section 12 lists them.

* `crates/beast-arena` is a binary crate. It depends on `beast-core` and `beast-engine`, and on
  `serde`, `toml` and `anyhow`; it reads its arguments by hand, as `xtask` does.
* `beast-engine` re-exports `StyleProfile` and `Component`, the types of the public field
  `EngineConfig::style`, so that the arena names the profiles of the engine it plays.
* `beast-arena plan <experiment.toml>`, `run <experiment.toml> [--engine <path>]`,
  `metrics <experiment.toml>` and `stats <experiment.toml>` read and write the directory
  `target/arena/<name>/`, where `<name>` is the name of the experiment; each stage reads only the
  files the stage before wrote there, so the results stay out of git.
* `run` takes fastchess from the environment variable `FASTCHESS`, as `cargo xtask match` does
  (ADR 0047), and the engine from `--engine`, `target/release/beast-uci` by default.
* `cargo xtask experiment <experiment.toml>` builds `beast-uci` and `beast-arena` in release and
  runs the four stages in order; README names it as the command that reproduces an experiment.

### Consequences

* Good, because the arena sees the profiles of the engine through the same crate that plays them.
* Good, because a failed stage is repeated without repeating the matches before it.
* Neutral, because `beast-engine` exports two types of a lower crate, as it already does for the
  search results.

### Confirmation

`cargo xtask arch` checks the dependencies of `beast-arena` against ARCHITECTURE.md; unit tests
check the parsing of the arguments and the paths of every stage.

## Pros and Cons of the Options

### `beast-engine` re-exports the style types, and `cargo xtask experiment` runs the four stages

* Good, because the crate graph is the one of section 12.
* Bad, because one command lives in `xtask`, apart from the arena.

### `beast-arena` depends on `beast-style` directly

* Good, because no type is re-exported.
* Bad, because the arena would depend on a crate that section 12 does not list.

### A fifth subcommand, `all`, in `beast-arena`

* Good, because the arena alone reproduces an experiment.
* Bad, because the arena would have a stage that section 12 does not list, and it still could not
  build the engine it runs.
