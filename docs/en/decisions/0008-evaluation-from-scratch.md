---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# Evaluation from scratch instead of incremental updates

## Context and Problem Statement

Evaluation is a pure function that depends only on `&Position` and the `EvalParams` weight set. It
can be recomputed in full every time, or some terms (for example, PSQT) can be updated
incrementally in `make_move`. How should the evaluation be computed?

## Considered Options

* Computation from scratch
* Incremental updates (incremental PSQT)

## Decision Outcome

Chosen option: "Computation from scratch", because an incremental PSQT would require `make_move` to
know about evaluation, which would couple layers 2 and 3.

### Consequences

* Good, because `Position` knows nothing about evaluation, and layer 2 does not depend on layer 3.
* Neutral, because if profiling shows that evaluation takes more than \~50% of the time, a pawn
  structure cache will be added; it will require a `Position::pawn_key()` method.

### Confirmation

`cargo xtask arch`: according to the dependency table, `beast-core` has no allowed dependencies, so
it cannot depend on `beast-eval`, and `make_move` cannot update the evaluation.

## Pros and Cons of the Options

### Computation from scratch

* Good, because layers 2 and 3 stay independent.

### Incremental updates (incremental PSQT)

* Bad, because `make_move` would have to know about evaluation, which would couple layers 2 and 3.
