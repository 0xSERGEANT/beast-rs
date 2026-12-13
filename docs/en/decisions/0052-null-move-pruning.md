---
status: accepted
date: 2026-12-13
---

# Null-move pruning

## Context and Problem Statement

Section 2 of the design doc puts null-move pruning first among the heuristics, and section 9 puts
it in `pvs`. The design doc does not say at which nodes the search passes, by how much it reduces
the depth of the pass, or how it guards against zugzwang. When and how does the search try a null
move?

## Decision Drivers

* The pass is tried only where it is a sound bet: the side to move would not lose by moving.
* The rules are those common in engines of this size, so that the test measures the heuristic and
  not an unusual variant of it.

## Considered Options

* A reduction that grows with depth, R = 3 + depth / 4
* A fixed reduction, R = 2 or R = 3

## Decision Outcome

Chosen option: "A reduction that grows with depth, R = 3 + depth / 4", because a deep node gains
more from a shallower pass while a shallow one keeps enough depth to see a threat.

* A node tries a null move when all of these hold: it is not a node of the principal variation;
  the side to move is not in check; the move that led to it was not a null move; the side to move
  has a piece other than pawns and its king; the remaining depth is at least 3; beta is not a mate
  score; the static evaluation is at least beta; and `allow_null_move(depth)` of the policy is
  `true` (ADR 0051).
* The search plays `make_null`, searches the position with the window (−beta, −beta + 1) to
  depth − 1 − R, where R = 3 + depth / 4 in whole plies, with the quiescence search when that depth
  is 0 or less, and plays `unmake_null`.
* A score of at least beta ends the node with that score, or with beta when it is a mate score,
  since a pass proves no mate. Beta is never a mate score here, since a bound of the window is
  no mate the node can claim: a mate that a node only bounds could be nearer the root than the
  node itself, which no search reaches and the transposition table cannot store. There is no
  verification search.

### Consequences

* Good, because positions where one side is far ahead are cut early.
* Neutral, because the static evaluation is computed at more nodes.
* Bad, because a zugzwang with pieces on the board can still mislead the search.

### Confirmation

Tests with a recording policy show the hook asked at the nodes the rules name and not at others;
a zugzwang position with pawns only is still solved; the mate and tactics tests still pass; the
bench fingerprint is updated; an SPRT accepts H1 (ADR 0048).

## Pros and Cons of the Options

### A reduction that grows with depth, R = 3 + depth / 4

* Good, because it saves more at deep nodes.
* Bad, because a threat deeper than the reduced depth is missed more often.

### A fixed reduction, R = 2 or R = 3

* Good, because it is the simplest form.
* Bad, because it saves too little at deep nodes, or too much at shallow ones.
