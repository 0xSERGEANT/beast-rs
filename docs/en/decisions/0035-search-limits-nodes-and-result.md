---
status: accepted
date: 2026-12-13
---

# Search limits, nodes and result

## Context and Problem Statement

Section 9 of the design doc gives `Limits` with a depth, a node count and a move time, a `stop`
flag, and a `SearchResult` whose `best` is a `Move`. ADR 0010 requires that a node-limited search
with cleared tables picks the same move and visits the same number of nodes for the same input,
and the regression bench sums those nodes. The design doc does not say what a node is, how often
each limit is checked, what the search returns when it stops in the middle of an iteration, how
deep it goes without a limit, what `IterationInfo` holds, or what `best` is in a position without
a legal move, where there is no move to give. How does the search count, stop and report?

## Decision Drivers

* A node limit gives the same result in every build and on every machine.
* The search always has a move to play when one exists.
* A position without legal moves has an honest result.

## Considered Options

* `best: Option<Move>`
* `best: Move`, as in the design doc

No other options were considered for the remaining rules below: each is the usual practice of
engines with iterative deepening, and none of them changes the public API.

## Decision Outcome

Chosen option: "`best: Option<Move>`", because a mated or stalemated root has no move, and `None`
says so, where any `Move` would be a move that is not legal there.

* A node is the root and every position that the search reaches by `make_move`, in the main
  search and in the quiescence search alike.
* The node limit is checked at every node, so the search visits exactly as many nodes as allowed.
  The `stop` flag and the move time are checked every 1024 nodes, and a stop by them is the only
  part of a search that depends on the machine.
* The result is that of the last completed iteration. Depth 1 is always completed, whatever the
  limits, so a position with a legal move always has a best move.
* Without a depth limit, iterations go up to depth 100. At `Ply::MAX` the search returns the
  static evaluation.
* `ponder` is the second move of the principal variation, if there is one.
* `IterationInfo` holds the depth, the score, the nodes so far, the elapsed time and the principal
  variation of the iteration. `SearchObserver::on_iteration` is called after every completed
  iteration.

### Consequences

* Good, because the node count of a node-limited search is a fingerprint of the code, the same in
  debug and release builds.
* Good, because the UCI layer prints `bestmove 0000` for `None` without a special move value.
* Neutral, because `SearchResult::best` differs from the design doc, recorded in the changes
  section.
* Bad, because a search stopped early by time throws away the incomplete iteration, even when it
  had already found a better move.

### Confirmation

Unit tests of `beast-search`: two searches with the same node limit visit the same number of
nodes and give the same result; a search limited to one node still completes depth 1; a mated and
a stalemated root give `best: None`; the observer is called once per completed iteration.

## Pros and Cons of the Options

### `best: Option<Move>`

* Good, because a position without legal moves is described as it is.
* Bad, because every caller handles `None`.

### `best: Move`, as in the design doc

* Good, because callers get a move without a check.
* Bad, because a root without legal moves needs a placeholder move that the position does not
  have.
