---
status: accepted
date: 2026-12-12
---

# Fuzzing toolchain and the short fuzz run

## Context and Problem Statement

The design doc tests `from_fen`, `parse_uci_move` and `parse_san` with `cargo-fuzz`: none of them
may panic on any input. `cargo-fuzz` builds its targets with libFuzzer and with compiler flags that
only a nightly compiler accepts, while `rust-toolchain.toml` pins the workspace to stable 1.99.1.
A fuzzer is also random by nature, while every other check of the project gives the same answer
on every run of one commit. Which compiler builds the fuzz targets, and how is the short run in CI
bounded?

## Decision Drivers

* Every other check stays on the pinned stable compiler.
* A check in CI fails only because of a change in the repository, not because a new compiler was
  released.
* The short run checks the same inputs on every run of one commit, like the other checks.
* A crash the fuzzer finds can be reproduced and stays visible as a test.

## Considered Options

* The `nightly` channel without a date
* A nightly of a fixed date, used only by `fuzz/`
* A time limit for each target in the short run
* A fixed seed and a fixed number of runs for each target in the short run

## Decision Outcome

Chosen options: "A nightly of a fixed date, used only by `fuzz/`" and "A fixed seed and a fixed
number of runs for each target in the short run", because a dated nightly changes only when a
commit changes it, as the stable version does, and a run bounded by the number of inputs does the
same work on a fast and on a slow machine.

* `fuzz/` is a package of its own, outside the workspace, with a `rust-toolchain.toml` that names
  the nightly by its date; the workspace keeps stable 1.99.1. A new date comes in a commit of its
  own, once the targets build and the short run passes with it.
* `cargo xtask fuzz-smoke` builds every target with that nightly and runs each one from an empty
  corpus, with libFuzzer's `-seed` fixed and `-runs` set, and fails if a target crashes. A CI job
  runs it on Linux. It is not part of `cargo xtask verify`, which needs only the stable toolchain.
* A longer run is started by hand with a time limit and is not part of CI.
* Corpora and crash files are not committed; `.gitignore` already excludes them. A crash becomes a
  named unit test of the parser in the same change as the fix, as
  [ADR 0026](0026-property-test-seeds-and-found-cases.md) does for property tests.

### Consequences

* Good, because a failure of the fuzz job points at a commit of the repository.
* Good, because the stable checks do not depend on a nightly compiler.
* Neutral, because the nightly date has to be moved forward by hand from time to time.
* Bad, because the short run sees only the inputs that one seed reaches within its runs; the long
  manual run and the property tests cover more.
* Bad, because libFuzzer may not run on every platform the project is developed on; the short run
  is checked only on the Linux runner of CI.

### Confirmation

`fuzz/rust-toolchain.toml` names a nightly by its date, the CI workflow has the fuzz job, and
`cargo xtask fuzz-smoke` prints the seed and the number of runs of each target. A unit test of
`xtask` checks the command line that `fuzz-smoke` builds for a target.

## Pros and Cons of the Options

### The `nightly` channel without a date

* Good, because the targets always build with the newest compiler and need no updates.
* Bad, because a new nightly can break the job without any change in the repository.

### A nightly of a fixed date, used only by `fuzz/`

* Good, because the compiler changes only with a commit.
* Bad, because the date has to be updated by hand.

### A time limit for each target in the short run

* Good, because the length of the CI job is known in advance.
* Bad, because a faster machine checks more inputs, so two runs of one commit differ.

### A fixed seed and a fixed number of runs for each target in the short run

* Good, because the same build checks the same inputs on every run.
* Bad, because the length of the job depends on the speed of the machine.
