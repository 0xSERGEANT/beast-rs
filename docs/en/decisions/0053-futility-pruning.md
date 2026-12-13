---
status: accepted
date: 2026-12-13
---

# Futility pruning

## Context and Problem Statement

Section 2 of the design doc lists futility pruning, section 9 places it in `pvs`, and section 10
lets a style keep moves that threaten the king through `allow_futility`. The design doc does not
say at which depths the search prunes, with which margins, or which moves it may skip. Which quiet
moves does the search skip near the leaves?

No other options were considered: the depths and margins are the classical ones of extended
futility pruning, which the test of ADR 0048 then accepts or rejects.

## Decision Drivers

* A move that can change the material balance or give check is never skipped.
* A node always has a score, so it never skips its first move.

## Considered Options

* The rules below

## Decision Outcome

Chosen option: "The rules below", because they are the classical form of the heuristic.

* At a node that is not of the principal variation, with remaining depth 1, 2 or 3 and the side to
  move not in check, the search computes the static evaluation once and a margin of 150, 300 or
  450 centipawns for that depth.
* When the evaluation plus the margin is at most alpha, a move is skipped when it is not the first
  move searched at the node, it is not a capture, it gives no check, and `allow_futility(facts,
  depth)` of the policy is `true` (ADR 0051).
* A skipped move does not count as searched, and the node returns the best score of the moves it
  searched.

### Consequences

* Good, because hopeless quiet moves near the leaves cost no search.
* Neutral, because a quiet move that would win material by a threat is skipped too, which the
  margins accept.

### Confirmation

Tests with a recording policy show the hook asked only for the moves the rules name; a policy that
refuses every pruning gives the node count of the search without the heuristic; the mate and
tactics tests still pass; the bench fingerprint is updated; an SPRT accepts H1 (ADR 0048).
