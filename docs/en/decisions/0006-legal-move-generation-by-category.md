---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# Legal-only move generation, split by category

## Context and Problem Statement

`Position` generates moves for the search, which walks them in `MovePicker` order and often gets a
cutoff on the very first move. Which moves should the generator return, and should it generate them
as a single list?

## Considered Options

* Legal moves only, split by category: `generate::<Captures>`, `<Quiets>`, `<Evasions>`
* Pseudo-legal moves
* A single generator for all moves

## Decision Outcome

Chosen option: "Legal moves only, split by category", because pseudo-legal generation shifts the
legality check to the search and weakens the API's guarantees, and a single generator would force
sorting the entire list even when a cutoff occurs on the very first move.

### Consequences

* Good, because the generator returns only legal moves, using pin masks and check-evasion masks.
* Neutral, because moves that do not come from the generator (the TT move, killer moves) are checked
  with a separate `is_legal(mv)` API call.

### Confirmation

Perft: node counts on reference positions up to depth 5 on every CI run. Differential test: the set
of legal moves matches the `shakmaty` crate over random games.

## Pros and Cons of the Options

### Legal moves only, split by category

* Good, because the API guarantees move legality.
* Good, because the entire list need not be sorted when a cutoff occurs on the very first move.

### Pseudo-legal moves

* Good, because generation is faster.
* Bad, because it shifts the legality check to the search and weakens the API's guarantees.

### A single generator for all moves

* Bad, because it would force sorting the entire list even when a cutoff occurs on the very first
  move.
