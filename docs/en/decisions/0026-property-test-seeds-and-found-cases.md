---
status: accepted
date: 2026-12-10
---

# Property test seeds and the cases they find

## Context and Problem Statement

Every property test of `beast-core` takes its configuration from one place, which starts the
random generator from a fixed seed. Every run therefore checks the same cases: a failure
reproduces exactly, but the tests never see a case outside that one sequence. Proptest by default
also writes the inputs of a failure into `proptest-regressions` files and replays them first in
later runs, and nothing decides whether these files belong in the repository. How are the seeds
chosen, and what happens to a case a property test finds?

## Decision Drivers

* A failure must reproduce exactly, from what the run printed.
* The ordinary test run is deterministic, as the reproducibility principle of the design doc
  requires.
* The tests should see more cases than one fixed sequence over time.
* A bug that a property test found should stay visible as a test that names it.

## Considered Options

* Only the fixed seed
* The fixed seed by default, `PROPTEST_RNG_SEED` to override it, and a CI job with a random seed
* `proptest-regressions` files committed to the repository
* No `proptest-regressions` files; every found case becomes a named unit test

## Decision Outcome

Chosen options: "The fixed seed by default, `PROPTEST_RNG_SEED` to override it, and a CI job with
a random seed" and "No `proptest-regressions` files; every found case becomes a named unit test",
because the ordinary run stays deterministic, the random job explores new cases while printing a
seed that reproduces any failure, and a named test says what it guards against, which a line of
hexadecimal in a regression file does not.

* The shared configuration reads `PROPTEST_RNG_SEED`; when it is not set, the fixed seed is used.
* A separate CI job chooses a new seed on every run, prints it before the tests start, and runs
  the property tests with it. Running the tests with `PROPTEST_RNG_SEED` set to that seed repeats
  the failure.
* Failure persistence is turned off in the shared configuration. A case that a property test finds
  is turned into a unit test named after the behavior it breaks, in the same change as the fix.

### Consequences

* Good, because `cargo xtask verify` and the main CI job stay deterministic.
* Good, because over time the random job checks cases that the fixed seed never reaches.
* Good, because every bug a property test found is listed by name among the tests.
* Bad, because the random job can fail on a change that did not cause the bug; its log gives the
  seed to reproduce the failure on the previous commit.

### Confirmation

A unit test checks that the shared configuration uses the fixed seed when `PROPTEST_RNG_SEED` is
not set and the given seed when it is, and that failure persistence is off. The CI workflow has
the random-seed job, and `cargo xtask verify` runs with the fixed seed.

## Pros and Cons of the Options

### Only the fixed seed

* Good, because every run is the same.
* Bad, because the tests never see a case outside one sequence.

### Fixed seed by default with an override and a random CI job

* Good, because the ordinary run is deterministic and new cases are still explored.
* Bad, because a failure of the random job may belong to an older change.

### `proptest-regressions` files in the repository

* Good, because proptest replays found cases without extra work.
* Bad, because a regression file records inputs, not the behavior they break.

### Found cases as named unit tests

* Good, because the name of the test documents the bug.
* Bad, because turning a case into a test is manual work.
