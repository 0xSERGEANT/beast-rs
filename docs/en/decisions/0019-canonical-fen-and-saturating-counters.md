---
status: accepted
date: 2026-12-10
---

# Canonical FEN and saturating move counters

## Context and Problem Statement

The design doc requires `from_fen(to_fen(p)) == p` for every reachable position, but the round
trip breaks after the fullmove number 65535: `from_fen` reads the number as a `u16`, the position
counts plies in a `u32`, and `to_fen` saturates the printed number, so the FEN of the position
after Black's move from `4k3/8/8/8/8/8/8/4K3 b - - 0 65535` reads back as a different position.
`from_fen` also accepts forms that `to_fen` never prints: a sign before a number (`+3`), adjacent
digits in the placement (`44`), castling letters in any order, several spaces between fields. Which
strings does `from_fen` accept, and how do the move counters behave at their limits?

## Decision Drivers

* The round trip holds for every position a `Position` can reach, at the limits as well.
* A fuzz target can check `from_fen` against an exact oracle.
* Chess GUIs send FENs that break the standard in known ways, such as the fullmove number 0 or
  missing counters.

## Considered Options

* The fullmove number in `StateInfo`, saturating at 65535, and a strict `from_fen`; leniency for
  GUIs in the UCI layer
* A wider fullmove type, so that `from_fen` accepts whatever `to_fen` prints
* A lenient `from_fen`, as in Stockfish, with the accepted forms documented

## Decision Outcome

Chosen option: "The fullmove number in `StateInfo`, saturating at 65535, and a strict `from_fen`",
because it is the only option that closes the round trip at the limit, and a strict parser gives
the fuzz target an exact oracle.

A wider type does not close the round trip: whatever its limit, a FEN at the limit with Black to
move prints, one move later, a number that `from_fen` rejects. Stockfish has the same gap at its
limit of 100 000.

The counters:

* The fullmove number is kept in `StateInfo` next to the halfmove clock. `make_move` after a move
  of Black increments it, saturating at 65535, and `unmake_move` restores it from the stack, as it
  restores the halfmove clock, which also saturates at 65535.
* Position equality compares the fullmove number, as the FEN records it, and no longer a ply
  count.
* No game reaches the limit: under the FIDE Laws the game ends after 75 moves of each side without
  a capture or a pawn move, which bounds a game to some thousands of moves.

The strict form, which is exactly what `to_fen` prints:

* Six fields separated by single spaces, with no space before the first or after the last.
* In the placement, digits from 1 to 8, never two digits in a row, eight squares in each rank.
* Castling letters in the order `KQkq`, each at most once, or `-`.
* Numbers in decimal without a sign or leading zeros: the halfmove clock from 0 to 65535, the
  fullmove number from 1 to 65535.
* The one normalization: an en passant square whose capture is not legal is accepted and printed
  back as `-` ([ADR 0015](0015-en-passant-square-only-when-capture-is-legal.md)).

The UCI layer repairs the known GUI forms, such as the fullmove number 0 or missing counters,
before it calls `from_fen`, so that the leniency stays at the protocol edge and out of the core.

### Consequences

* Good, because `from_fen(to_fen(p)) == p` holds for every position, the ones at the counter
  limits included.
* Good, because `to_fen(from_fen(s)) == s` for every accepted `s`, up to the en passant
  normalization, which a fuzz target can check on any input.
* Neutral, because at the limit the fullmove number stops changing, which no game reaches.
* Bad, because a FEN that a GUI writes against the standard reaches the core only through the
  repair in the UCI layer.

### Confirmation

Unit tests: the round trip after Black's move from the fullmove number 65535 and after a quiet
move from the halfmove clock 65535; one test per non-canonical form, each rejected with its
`FenError`. A property test over random games checks `to_fen(from_fen(s)) == s` for every FEN
printed along the way, and a fuzz target checks the same on arbitrary input that `from_fen`
accepts.

## Pros and Cons of the Options

### Fullmove number in `StateInfo`, strict `from_fen`

* Good, because the round trip holds at the limits.
* Good, because `from_fen` and `to_fen` define the same language.
* Bad, because the number saturates instead of growing, at a limit no game reaches.

### A wider fullmove type

* Good, because the number never saturates in practice.
* Bad, because the round trip still breaks one move after a FEN at the new limit.

### A lenient `from_fen`

* Good, because FENs from any GUI are read as they are.
* Bad, because `to_fen(from_fen(s)) == s` no longer holds, and the fuzz target loses its oracle.
* Bad, because every accepted variant has to be documented and tested in the core.
