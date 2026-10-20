---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# Make/unmake with a `StateInfo` stack instead of copy-make

## Context and Problem Statement

At every node the search makes a move, explores the position, and goes back. How should `Position`
undo a move?

## Considered Options

* `make_move` / `unmake_move` with an internal `StateInfo` stack
* An exposed `Undo` structure
* Copy-make

## Decision Outcome

Chosen option: "`make_move` / `unmake_move` with an internal `StateInfo` stack", because an exposed
`Undo` structure would make it possible to undo the wrong move by mistake, and copy-make costs
about 200 bytes per node.

### Consequences

* Good, because `unmake_move()` takes no arguments: the state needed to undo a move is kept in the
  private `history: Vec<StateInfo>` inside `Position`.

### Confirmation

`make_move(m)` followed by `unmake_move()` restores the original position bit for bit, including
the key. `debug_assert!` and a proptest property enforce this invariant.

## Pros and Cons of the Options

### `make_move` / `unmake_move` with an internal `StateInfo` stack

* Good, because only the last move made can be undone.

### An exposed `Undo` structure

* Bad, because it would make it possible to undo the wrong move by mistake.

### Copy-make

* Good, because it is simpler.
* Bad, because it costs about 200 bytes per node.
