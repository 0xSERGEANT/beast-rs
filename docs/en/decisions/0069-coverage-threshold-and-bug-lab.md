---
status: accepted
date: 2026-12-14
---

# Coverage threshold and bug-lab

## Context and Problem Statement

Section 13 of the design doc sets a coverage target of at least 90% for `beast-core`,
`beast-eval`, `beast-search` and `beast-style`, and a bug-lab of at least 25 patches, each a
typical engine defect, applied one at a time to a clean copy of the code, each of which must make a
test fail. ADR 0029 measures `beast-core` without a threshold. Which coverage is measured and how is
it enforced, and how are the bug-lab patches written and run?

## Decision Drivers

* The threshold holds for each crate, so one well-tested crate does not hide another.
* Generated code, which no test is written for, stays outside the metric.
* The bug-lab never touches the working copy, and a patch that no longer applies is reported.

## Considered Options

* The tests of the crate a patch changes
* The tests of the whole workspace for every patch

## Decision Outcome

Chosen option: "The tests of the crate a patch changes", because those are the tests written for
the code the defect is in, and 27 runs of them take minutes rather than an hour.

* `cargo xtask coverage` runs the tests of the four crates once under `cargo-llvm-cov`, prints the
  coverage of every file, writes the HTML report, sums the lines of each crate from the JSON
  summary and fails when a crate is below 90% of its lines. `build.rs` and the code it generates
  into `OUT_DIR`, the attack tables and the Zobrist keys of `beast-core`, are outside the metric.
  The `coverage` job of CI runs it, so the threshold is enforced there.
* A bug-lab patch is a file `buglab/NN-name.patch`: a line `Defect:` describing the defect, a line
  `Base:` with the commit it was written against, and the diff of `git diff`.
* `cargo xtask buglab` checks out `HEAD` as a detached worktree in `target/buglab/tree`, applies each
  patch in turn to the restored tree, runs `cargo test` of the crate of the first file it changes
  with its own target directory, prints the tests that failed, and fails when a patch does not
  apply or no test fails. A patch that does not apply after a change of the code is updated with
  that change.
* The table of each defect and the tests that caught it is in `docs/en/results.md` and
  `docs/ua/results.md`.

### Consequences

* Good, because a defect is caught by the tests of its own layer, as section 13 intends.
* Good, because the coverage threshold is enforced in CI for each crate.
* Bad, because a defect that only the tests of another crate would catch counts as missed.

### Confirmation

Unit tests of `xtask` check the crates and threshold of the coverage, how the lines are summed by
crate, how a patch is described, how the failed tests are read, and that `buglab/` holds at least
25 patches on crates.

## Pros and Cons of the Options

### The tests of the crate a patch changes

* Good, because only the changed crate and its tests are rebuilt.
* Bad, because the tests of the crates above it do not run.

### The tests of the whole workspace for every patch

* Good, because any test of the workspace can catch a defect.
* Bad, because every patch rebuilds and runs every crate above the changed one.
