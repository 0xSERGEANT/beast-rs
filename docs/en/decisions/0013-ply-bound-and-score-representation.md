---
status: accepted
date: 2026-10-20
decision-makers: 0xSERGEANT
---

# `Ply` bound and `Score` representation

## Context and Problem Statement

The design doc defines `Score` as an `i32` with a separate range for mates and `Ply` as a `u16`,
the distance from the root. The transposition table stores compressed entries with ply-adjusted
mate scores, and killer moves are stored per ply. What exact values should mates have, and how far
from the root can the search go?

The decision was made while implementing the domain types in `beast-core` and recorded right after.

## Decision Drivers

* Any mate is above any centipawn score, and a faster mate is above a slower one.
* A centipawn score never falls into the mate range.
* A transposition table entry must be compact.
* Tables indexed by ply have a finite size.
* An invalid value cannot be constructed.

## Considered Options

* `MATE` = 32,000, `Ply` at most 255, centipawn scores clamped
* `MATE` = 1,000,000, `Ply` over the whole `u16` range
* `Score::cp` returning `Option` instead of clamping

## Decision Outcome

Chosen option: "`MATE` = 32,000, `Ply` at most 255, centipawn scores clamped", because every score
then fits in an `i16`, per-ply tables have a fixed size, and `Score::cp` guarantees the invariant
without checks in the calling code.

### Consequences

* Good, because every `Score` lies within ±32,000 and takes two bytes in a transposition table
  entry.
* Good, because killer move tables and the search stack can be arrays of `Ply::MAX + 1` elements.
* Good, because a mate in `ply` plies is `32,000 - ply` and centipawn scores are clamped to
  ±31,744, so ordinary comparison orders all scores correctly.
* Bad, because `Ply::new` and `Ply::next` return `Option`, and the search has to stop at
  `Ply::MAX`.
* Neutral, because `Ply` stays a `u16`, as in the design doc, but its range is narrowed to
  `0..=255`; this deviation is recorded in the "Changes after approval" section.

### Confirmation

`Score` arithmetic tests in `beast-core`: a mate in `ply` is above any centipawn score, a faster
mate is above a slower one, `Score::cp` never yields a mate for any `i32`, `to_uci` prints `cp N`
and `mate N`; `Ply::MAX.next()` returns `None`.

## Pros and Cons of the Options

### `MATE` = 32,000, `Ply` at most 255, centipawn scores clamped

* Good, because every score fits in an `i16`.
* Good, because per-ply tables have a fixed size.
* Bad, because the search is limited to 255 plies from the root.

### `MATE` = 1,000,000, `Ply` over the whole `u16` range

* Good, because every `u16` value is a valid `Ply`, and `Ply::new` cannot fail.
* Bad, because a score does not fit in an `i16`, and a transposition table entry needs four bytes
  or a separate re-encoding.
* Bad, because per-ply tables still need a bound of their own.

### `Score::cp` returning `Option` instead of clamping

* Good, because going out of range is explicit.
* Bad, because every evaluation result would have to be unwrapped in hot code, although real
  scores are far from the bound.
