---
status: accepted
date: 2026-12-10
---

# The record of the last change and misuse checks in every build

## Context and Problem Statement

`StateInfo` keeps the last move as an `Option<Move>`, and `None` means both "the position was set
up" and "the last change was a null move". `unmake_null` tells them apart only with a
`debug_assert!`, so in a release build `unmake_null` after `make_move` pops the state without
moving the piece back and silently corrupts the position. The other checks of misuse are
`debug_assert!` as well: a move of an opponent's piece and a null move in check go unnoticed in
release. The null move also increments the halfmove clock, which surprises a reader of the API.
How does the position record what to undo, which misuse does it detect in every build, and what
does a null move do to the counters?

## Decision Drivers

* A wrong call must not corrupt a position silently in the build the experiments run.
* The checks must not slow down the search measurably.
* Stockfish keeps every such check in debug builds only, for speed.

## Considered Options

* An enum of the last change, checked in every build
* `Option<Move>` with debug-only checks, as in Stockfish
* One undo function for moves and null moves
* O(1) misuse checks in every build, expensive checks in debug builds only
* All misuse checks in debug builds only, as in Stockfish
* A null move that leaves the move counters unchanged, as in Stockfish
* A null move that increments the halfmove clock

## Decision Outcome

Chosen options: "An enum of the last change, checked in every build", "O(1) misuse checks in every
build", and "A null move that leaves the move counters unchanged", because the enum makes the
ambiguous state impossible to write, a check that costs one comparison per call cannot be measured
against the work of making a move, and a null move is a pass of the search, not a move of the game.

`StateInfo` records the last change as one of three values: the position was set up; a null move;
a move together with the piece it captured, if any. The API panics in every build, with a message
that names the call and the FEN of the position, when:

* `unmake_move` is called and the last change is not a move;
* `unmake_null` is called and the last change is not a null move;
* `make_move` gets a move whose origin square does not hold a piece of the side to move;
* `make_null` is called in check.

Checks that cost a move generation stay `debug_assert!`: `make_move` tests the move with
`is_legal`, and every change ends with the invariant check of
[ADR 0018](0018-valid-position-rules.md).

`is_capture`, `captured_piece`, `gives_check` and `see_ge` expect a legal move of the position and
check nothing: for any other move their answer is unspecified, for example `is_capture` is true
for `e1d1` in the starting position. `is_legal` is the method that accepts any move.

`make_null` changes neither the halfmove clock nor the fullmove number; only the side to move, the
en passant square and the start of the repetition search change.

### Consequences

* Good, because no sequence of calls on the public API corrupts a position silently; every wrong
  pairing of make and unmake panics with a message.
* Good, because the halfmove clock counts only moves of the game.
* Neutral, because the cost of the checks in every build is one comparison per call; the search
  bench, once it exists, shows whether it can be measured.
* Bad, because the engine panics where Stockfish would go on with a corrupt position; in a match
  that is a lost game instead of a wrong one.

### Confirmation

`#[should_panic]` tests, one per wrong call: `unmake_move` after setup and after `make_null`,
`unmake_null` after setup and after `make_move`, `make_move` from an empty square and with a piece
of the opponent, `make_null` in check. A CI job runs the tests of `beast-core` in a release build,
so the checks are tested where `debug_assert!` is off. A unit test checks that a null move leaves
both counters unchanged.

## Pros and Cons of the Options

### An enum of the last change, checked in every build

* Good, because "set up" and "after a null move" are different values.
* Good, because a wrong undo panics in every build.

### `Option<Move>` with debug-only checks

* Good, because it costs nothing in release.
* Bad, because a wrong undo in release corrupts the position silently.

### One undo function

* Good, because the caller cannot pick the wrong undo.
* Bad, because it changes the API of the design doc, and the search reads better with
  `make_move` and `unmake_move` in pairs.

### O(1) misuse checks in every build

* Good, because misuse is caught where the experiments run.
* Neutral, because each check costs one comparison.

### All misuse checks in debug builds only

* Good, because release builds do no extra work.
* Bad, because misuse in release goes unnoticed.

### A null move that leaves the move counters unchanged

* Good, because the counters count only moves of the game.
* Good, because the search behaves as in Stockfish, where this is tested.

### A null move that increments the halfmove clock

* Bad, because a pass of the search moves the position closer to the fifty-move rule.
