---
status: accepted
date: 2026-12-14
---

# Mutation testing

## Context and Problem Statement

Section 13 of the design doc requires at least 85% of the mutants of `beast-core` and `beast-eval`
to be killed, and asks for the share of `beast-search` and `beast-style` to be measured and
analyzed without a threshold, since search and style have many equivalent mutants. Which tool
counts the mutants, what counts as killed, and how are the survivors handled?

## Decision Drivers

* The count is reproducible with one command, and its outcome is kept for the analysis.
* The share leaves out mutants that do not build, which no test can kill.
* Every survivor is classified, and a gap in the tests is closed by a test.

## Considered Options

* Caught and timed-out mutants as killed
* Caught mutants only as killed

## Decision Outcome

Chosen option: "Caught and timed-out mutants as killed", because a mutant that makes the tests
hang, such as a loop that never ends, is detected by the test run just as a failing test is.

* `cargo xtask mutants [crate…] [--jobs N]` runs `cargo-mutants` 27.1.0 on each crate in turn, with
  six copies of the tree at once unless `--jobs` says, and writes its outcomes to
  `target/mutants/<crate>/mutants.out/`. The share of killed mutants is caught and timed-out
  mutants over the viable ones; unviable mutants do not count. The command fails when
  `beast-core` or `beast-eval` is below 85%, and only reports `beast-search` and `beast-style`.
* Every missed mutant is classified in `docs/en/results.md` and `docs/ua/results.md`: a gap,
  closed by a test in the same change; equivalent, when no input can tell it from the code; or
  acceptable, when it changes only speed or a tuning choice that no correctness test fixes.
* CI does not run it: the mutants of `beast-core` take more than an hour on eight copies.

### Consequences

* Good, because the thresholds of section 13 are checked by one command.
* Good, because each survivor has a recorded reason.
* Bad, because the share depends on the mutants `cargo-mutants` generates, which change with its
  version.

### Confirmation

Unit tests of `xtask` check the thresholds of the four crates, the arguments, the counts read from
`outcomes.json` and the share, with timed-out mutants killed and unviable ones left out.

## Pros and Cons of the Options

### Caught and timed-out mutants as killed

* Good, because a mutant that hangs the tests is found by them.
* Bad, because a slow but correct mutant would count as killed if it passed the timeout.

### Caught mutants only as killed

* Good, because only a failing assertion counts.
* Bad, because a mutant that makes a loop endless would count against the tests that stop it.
