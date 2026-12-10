---
status: accepted
date: 2026-12-10
---

# `SquareSet` and an opaque Zobrist key instead of public bitboards

## Context and Problem Statement

Code above the Position API never deals with the `Bitboard` type, raw `u64` values, or attack
tables. At the same time, evaluation and search need fast operations on sets of squares, and the
transposition table and repetition detection need a position key. How do we give the upper layers
these capabilities without exposing the board representation?

## Decision Drivers

* Preserve the speed of bitboards.
* Do not expose bitboards outside `beast-core`.
* Switching to a different board representation must not require changes in the upper layers.
* The transposition table and repetition detection need a position key.

## Considered Options

* An opaque `SquareSet` type and the Zobrist key as an opaque `u64`
* Public bitboards

## Decision Outcome

Chosen option: "An opaque `SquareSet` type and the Zobrist key as an opaque `u64`", because it
preserves the speed of bitboards without exposing them.

On 2026-12-10 the key part of this decision was replaced by
[ADR 0024](0024-zobrist-key-newtype.md): the key is a `Key` newtype instead of a plain `u64`. The
`SquareSet` part stays.

### Consequences

* Good, because to evaluation and search `SquareSet` is an ordinary set of squares with domain
  operations: set operations, iteration, and domain-specific shifts.
* Good, because the internal representation of `SquareSet` is hidden, so switching to a different
  board representation will not require changes in the upper layers.
* Good, because the Zobrist key is available to the transposition table and repetition detection
  through `Position::key()`, while its internal structure stays hidden.

### Confirmation

A `SquareSet` can be created from a raw `u64` only through a `pub(crate)` constructor, that is,
only within `beast-core`; such code does not compile anywhere else.

## Pros and Cons of the Options

### An opaque `SquareSet` type and the Zobrist key as an opaque `u64`

* Good, because it preserves the speed of bitboards.
* Good, because the upper layers do not depend on the board representation.

### Public bitboards

* Bad, because the upper layers would depend on the board representation, and changing it would
  require changes in them.
