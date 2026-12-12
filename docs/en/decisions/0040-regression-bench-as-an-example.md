---
status: accepted
date: 2026-12-13
---

# Regression bench as an example of `beast-search`

## Context and Problem Statement

ADR 0010 and section 13 of the design doc call for a regression bench: a fixed set of
node-limited positions whose total node count is the fingerprint of the version, compared when a
refactoring must not change play. The bench needs a concrete evaluation, but `beast-search` sees
only the `Evaluator` trait (ADR 0003), `beast-engine`, which wires the concrete parts together,
does not exist yet, and `xtask` depends on no crate of the workspace. Where does the bench live,
and what does it run?

## Decision Drivers

* The bench measures the search with the evaluation the engine plays with.
* The search code still cannot reach `ClassicalEval`.
* The fingerprint is the same on every machine (ADR 0010).

## Considered Options

* An example of `beast-search` with `beast-eval` as a dev-dependency
* `xtask` depending on `beast-search` and `beast-eval`

## Decision Outcome

Chosen option: "An example of `beast-search` with `beast-eval` as a dev-dependency", because the
dev-dependency enables `classical` only for tests and examples, so the library of `beast-search`
still sees only the trait, and `xtask` keeps no dependency on the engine.

* `crates/beast-search/examples/bench.rs` searches 12 positions, the six perft positions and six
  middlegame positions, with `ClassicalEval` and `ClassicalPolicy`, 50 000 nodes each, clearing
  the search tables before each position.
* It prints the nodes and the best move of each position and then `bench: <total> nodes`.
* `cargo xtask bench` runs the example in a release build.

### Consequences

* Good, because `cargo check -p beast-search` builds no dev-dependency, so the check of ADR 0003
  still fails if the library names `ClassicalEval`.
* Neutral, because the bench can move to `beast-engine` once that crate wires the engine together.

### Confirmation

`cargo xtask bench` prints the same total twice in a row and in debug and release builds; the
manifest of `beast-search` has `beast-eval` with `classical` only under `dev-dependencies`.

## Pros and Cons of the Options

### An example of `beast-search` with `beast-eval` as a dev-dependency

* Good, because the bench sits next to the code it measures.
* Bad, because tests of `beast-search` could use `ClassicalEval`, which only review prevents.

### `xtask` depending on `beast-search` and `beast-eval`

* Good, because the engine crates stay free of bench code.
* Bad, because `xtask`, the checker of the architecture, then depends on the crates it checks.
