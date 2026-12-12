---
status: accepted
date: 2026-12-12
---

# King zone in the Position API

## Context and Problem Statement

Three layers of the design doc use the king zone: the king safety term of the evaluation counts
the attacks on it, `MoveFacts::hits_king_zone` in the search marks moves that attack it, and the
king pressure metric of `beast-arena` counts the pieces that attack it. `beast-search` knows
`beast-eval` only through the `Evaluator` trait, so a function in `beast-eval` is out of its
reach. The design doc does not say which squares the zone holds or where it is computed. Where is
the king zone defined?

## Decision Drivers

* Every layer that uses the king zone means the same squares.
* Code above the Position API sees squares only as `SquareSet`.

## Considered Options

* `Position::king_zone` in the Position API
* A king zone function in each crate that needs it

## Decision Outcome

Chosen option: "`Position::king_zone` in the Position API", because it is the one place that the
evaluation, the search and the arena all reach, so the three cannot disagree about the zone.

* `Position::king_zone(&self, c: Color) -> SquareSet` returns the square of the king of `c` and
  every square that king attacks: nine squares in the middle of the board, fewer on an edge.

### Consequences

* Good, because the king safety term, `hits_king_zone` and the king pressure metric use one
  definition.
* Neutral, because the Position API of section 7 of the design doc gains one method, recorded in
  the changes section.

### Confirmation

A unit test of `beast-core` checks the zone of a king in the middle of the board, on an edge and
in a corner, and that the zone of a mirrored position is the mirrored zone.

## Pros and Cons of the Options

### `Position::king_zone` in the Position API

* Good, because every layer reaches it through the API it already uses.
* Bad, because the Position API grows by a method that only the layers above need.

### A king zone function in each crate that needs it

* Good, because the Position API stays as the design doc lists it.
* Bad, because three copies of one definition can drift apart.
