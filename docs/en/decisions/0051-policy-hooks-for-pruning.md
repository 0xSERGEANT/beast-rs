---
status: accepted
date: 2026-12-13
---

# Policy hooks for pruning

## Context and Problem Statement

Section 2 of the design doc asks the search to consult `SearchPolicy` wherever it prunes or
reduces, and section 9 names `allow_futility` and `lmr_adjustment` without saying how the
adjustment applies or when the facts of a move are computed. Null-move pruning, which prunes too,
has no method there, and the SEE pruning of the quiescence search already consults the policy
since ADR 0038, without an SPRT of its own. Which hooks does the search get, and does the SEE
pruning get a test?

## Decision Drivers

* Every heuristic that prunes or reduces asks the policy at the place it decides.
* `ClassicalPolicy` stays without code, and the hooks cost nothing when no heuristic needs them.
* Every heuristic of the minimum set has the evidence ADR 0012 asks for.

## Considered Options

* A hook for null-move pruning, `allow_null_move`
* No hook for null-move pruning
* The SEE pruning of the quiescence search as part of the baseline
* A separate SPRT of the SEE pruning of the quiescence search

## Decision Outcome

Chosen options: "A hook for null-move pruning, `allow_null_move`", because every heuristic then
consults the policy as section 2 asks, and "The SEE pruning of the quiescence search as part of the
baseline", because no earlier version of the engine lacks it.

* `SearchPolicy` gains three methods with the defaults of the classical engine:
  `allow_null_move(&self, depth: Depth) -> bool` (`true`), `allow_futility(&self, facts:
  &MoveFacts, depth: Depth) -> bool` (`true`) and `lmr_adjustment(&self, facts: &MoveFacts, depth:
  Depth) -> i32` (`0`).
* `lmr_adjustment` is added to the reduction in plies; a negative value reduces less. The search
  bounds the sum as ADR 0054 says.
* Null-move pruning has no `MoveFacts`, since it plays no move; its hook gets the depth.
* The search computes the facts of a quiet move only when futility pruning or a reduction
  considers it, so a move searched in full costs no more than before.
* Each method arrives with its heuristic, in the same change.
* The SEE pruning of the quiescence search, shipped with ADR 0038, is part of the version every
  SPRT starts from and gets no test of its own.

### Consequences

* Good, because a style changes any pruning decision through the policy alone.
* Neutral, because `allow_null_move` has no parameter of `StyleProfile` behind it yet.
* Neutral, because the SEE pruning of the quiescence search has no measured gain.

### Confirmation

A test policy that records its calls shows that each hook is asked where its heuristic decides,
and that a policy that refuses every pruning makes the search visit the nodes it visits without
the heuristic.

## Pros and Cons of the Options

### A hook for null-move pruning, `allow_null_move`

* Good, because every pruning decision goes through the policy.
* Bad, because the method has no user until a style needs it.

### No hook for null-move pruning

* Good, because the trait stays as in the design doc.
* Bad, because one pruning decision would be out of reach of a style.

### The SEE pruning of the quiescence search as part of the baseline

* Good, because it costs no test of a version that never existed.
* Bad, because its gain is not measured.

### A separate SPRT of the SEE pruning of the quiescence search

* Good, because every heuristic of the minimum set would have a test.
* Bad, because the base would be a version built only for the test, without the pruning.
