---
status: accepted
date: 2026-12-10
---

# The Zobrist key as a `Key` newtype

## Context and Problem Statement

[ADR 0002](0002-square-set-and-opaque-zobrist-key.md) exposes the Zobrist key as an "opaque `u64`",
but a plain `u64` is not opaque: code above the Position API can add it to a node count, pass it
as a seed, or build one from any number. Layer 0 already separates `Depth` and `Ply` for the same
reason. The transposition table, on the other hand, needs the bits of the key for its index and
its check value. How is the key exposed?

## Decision Drivers

* A key cannot be mixed with other numbers or made up outside `beast-core`.
* The transposition table reads the bits of a key.
* Wrapping must cost nothing at run time.

## Considered Options

* A `Key` newtype with a read-only accessor for its bits
* A plain `u64`, as in ADR 0002 and in Stockfish

## Decision Outcome

Chosen option: "A `Key` newtype", because it makes the opacity that ADR 0002 intends a property of
the type, at no run-time cost, the same way `Depth` and `Ply` keep remaining depth and distance from
the root apart. This replaces the key part of ADR 0002; its `SquareSet` part stays.

`Key` is a layer 0 type that wraps a `u64`. `Position::key` returns it, it is `Copy`, `Eq`, `Hash`
and `Debug`, and `Key::get` returns its bits for the transposition table. A `Key` is created only
inside `beast-core`, by a `pub(crate)` constructor, as a `SquareSet` is.

### Consequences

* Good, because arithmetic between a key and other numbers does not compile.
* Good, because a key from outside `beast-core` can only be one that a position produced.
* Neutral, because the transposition table calls `get` once per probe.
* Bad, because the design doc API changes: `key` returns `Key` instead of `u64`.

### Confirmation

`compile_fail` doctests on `Key`: a `Key` cannot be built from a `u64` outside `beast-core`, and a
`Key` cannot be added to a `u64`. Unit tests check that `get` returns the bits the position keeps
and that equal positions give equal keys.

## Pros and Cons of the Options

### A `Key` newtype

* Good, because misuse is a compile error.
* Good, because it costs nothing at run time.
* Bad, because the transposition table reads the bits through a method.

### A plain `u64`

* Good, because the transposition table uses the key directly.
* Bad, because the key is opaque only by convention.
