---
status: accepted
date: 2026-12-13
---

# Raw value of a score

## Context and Problem Statement

`Score` in `beast-core` hides its value: section 5 of the design doc gives it `mate_in`,
`is_mate` and `to_uci`, and `Score::cp` clamps every centipawn value below the mates
(ADR 0013). The search needs more than that. Principal variation search searches with a null
window just above alpha, which is the score one above it. The transposition table stores a
score in an `i16` (ADR 0036) and moves a mate score by the ply when it stores and loads it, which
needs the value as a number and a mate score built from a number. How does the search get at the
value of a score?

## Decision Drivers

* A `Score` stays within ±32 000, so every score still fits in an `i16`.
* Layer 0 knows nothing about the search tables.

## Considered Options

* `Score::get` and `Score::from_raw`
* Search-specific methods on `Score`

## Decision Outcome

Chosen option: "`Score::get` and `Score::from_raw`", because two general methods, like
`Depth::get` and `Depth::new`, cover every use, and the rules of the transposition table stay in
the search.

* `Score::get(self) -> i32` returns the value: centipawns, or `±(32 000 - ply)` for a mate.
* `Score::from_raw(value: i32) -> Option<Score>` returns the score of a value within ±32 000, and
  `None` beyond it.
* The search builds a null window, and moves mate scores by the ply, with these two methods.

### Consequences

* Good, because the search does every score computation it needs without a special method in
  layer 0.
* Neutral, because section 5 of the design doc gains two operations of `Score`, recorded in the
  changes section.
* Bad, because the encoding of mates becomes visible to callers, which must use `is_mate` rather
  than compare values by hand.

### Confirmation

Unit tests of `Score`: `from_raw(s.get())` gives back `s` for centipawn and mate scores,
`from_raw` accepts ±32 000 and refuses one beyond, and a value read back by `from_raw` in the
mate range is a mate.

## Pros and Cons of the Options

### `Score::get` and `Score::from_raw`

* Good, because they are general and small.
* Bad, because a caller can build any score in range, a mate included, from a number.

### Search-specific methods on `Score`

* Good, because no raw value leaves `beast-core`.
* Bad, because the step of a null window and the ply adjustment of the transposition table move
  into layer 0, which then knows how the search stores scores.
