---
status: accepted
date: 2026-12-13
---

# Late move reductions

## Context and Problem Statement

Section 2 of the design doc lists late move reductions, section 9 places them in `pvs`, and
section 10 lets a style reduce moves that threaten the king less through `lmr_adjustment`. The
design doc does not say which moves are reduced, by how much, or when a reduced move is searched
again. Which moves does the search reduce, and how?

No other options were considered: the formula is the logarithmic one common in engines with the
same move ordering, which the test of ADR 0048 then accepts or rejects.

## Decision Drivers

* Only moves that the ordering puts late, and that change little by themselves, are reduced.
* A reduced move that turns out good is searched again at full depth.

## Considered Options

* The rules below

## Decision Outcome

Chosen option: "The rules below", because they are the common form of the heuristic.

* A move is reduced when the remaining depth is at least 3, the side to move is not in check, the
  move comes from the quiet stage of the move picker, after the move of the transposition table,
  the good captures and the killer moves (ADR 0037), and it gives no check.
* For the i-th move searched at a node, counted from 1, at depth d the reduction is
  ⌊0.75 + ln d · ln i / 2.25⌋, one less at a node of the principal variation, plus
  `lmr_adjustment(facts, depth)` of the policy (ADR 0051), and is bounded to [0, d − 2].
* A move with a reduction of 0 is searched as without the heuristic.
* The move is searched with the null window to the reduced depth; when its score is above alpha, it
  is searched again at full depth, and the principal variation search proceeds from there as
  before.

### Consequences

* Good, because late quiet moves cost a fraction of a full search.
* Neutral, because a quiet move ordered late that is in fact strong needs a second search.

### Confirmation

Tests with a recording policy show the adjustment asked only for the moves the rules name; a policy
whose adjustment cancels every reduction gives the node count of the search without the heuristic;
the mate and tactics tests still pass; the bench fingerprint is updated; an SPRT accepts H1
(ADR 0048).
