---
status: accepted
date: 2026-12-13
---

# Time policy and the limits of `go`

## Context and Problem Statement

Section 11 of the design doc gives `TimePolicy` the variants `FixedPerMove`, `Nodes` and
`Depth`, gives each move a fixed budget of tens of milliseconds by default regardless of the
clock, and names the options `Hash` and `NodesPerMove`. The UCI `go` command can carry its own
limits (`depth`, `nodes`, `movetime`, `infinite`), the clocks (`wtime`, `btime`, `winc`, `binc`,
`movestogo`), `ponder` and `searchmoves`. The design doc does not say which wins when both a
policy and `go` give a limit, what the default budget is, what keeps a fixed budget from losing on
time, or what the engine does with pondering and `searchmoves`. How does `beast_engine::time`
turn a `go` into `Limits`?

No other options were considered: the rules below follow the design doc and the UCI description,
and fill each gap in the simplest way that keeps the node-limited mode exact.

## Decision Drivers

* The limits a `go` names are obeyed exactly, so a GUI or a test can ask for a node count.
* A fixed budget never loses a game on time.
* The engine offers only what the searcher can do.

## Considered Options

* The rules below

## Decision Outcome

Chosen option: "The rules below", because each rule either is the UCI description or follows from
the design doc.

* The default policy is `FixedPerMove(50 ms)`, the 50 ms per move of section 12.
* A `go` with `infinite` or `ponder` searches until `stop`.
* Otherwise a `go` with `depth`, `nodes` or `movetime` searches with those limits, every one it
  names, and the policy is not used.
* Otherwise the policy decides. `FixedPerMove(d)` searches for `d`, but never more than a
  twentieth of the side's own remaining time when `go` gives it. `Nodes(n)` searches `n` nodes and
  `Depth(d)` to depth `d`.
* The option `Hash` sets the transposition table from 1 to 1024 MB, 16 by default. The option
  `NodesPerMove`, from 0 to 1 000 000 000, makes the policy `Nodes(n)` when it is above 0, and
  returns to the configured policy at 0.
* The engine does not offer the `Ponder` option. A `go ponder` still searches until `stop`, and a
  `ponderhit` acts as `stop`, so a GUI that ponders anyway gets a legal move.
* `searchmoves` is read and ignored, and the engine reports it with an `info string`: the searcher
  searches every root move.

### Consequences

* Good, because `go nodes N` or `NodesPerMove` gives the deterministic mode of section 2 without
  any clock.
* Good, because a twentieth of the clock leaves room for about twenty moves even when the fixed
  budget is larger than the clock allows.
* Neutral, because the clock does not shape the budget beyond that cap; time management is not in
  the MVP.
* Bad, because `searchmoves` does not restrict the search.

### Confirmation

Unit tests of `beast_engine::time`: each kind of `go` gives the limits above, the cap applies with
little time left, and `NodesPerMove` overrides and restores the policy.
