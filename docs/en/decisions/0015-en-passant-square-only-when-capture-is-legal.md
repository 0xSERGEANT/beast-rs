---
status: accepted
date: 2026-11-23
decision-makers: 0xSERGEANT
---

# The en passant square is kept only when the capture is legal

## Context and Problem Statement

After a pawn's double step the opponent may capture it en passant, but only on the next move and
only if one of their pawns stands next to it and the capture does not expose their own king. The
en passant square is part of the Zobrist key, of the position comparison for the repetition rule,
and of FEN. When should `Position` keep the en passant square?

## Decision Drivers

* Two positions with the same possible moves are the same position for the repetition rule
  (FIDE), so they must have the same key as well.
* `from_fen(to_fen(p)) == p` for every reachable position.

## Considered Options

* Only if the en passant capture is legal
* If an enemy pawn stands next to the pawn, without checking pins
* Always after a double step

## Decision Outcome

Chosen option: "Only if the en passant capture is legal", because then the square exists exactly
when it changes the set of legal moves, and the Zobrist key and the repetition rule agree with the
FIDE definition.

### Consequences

* Good, because positions that differ only by an impossible en passant capture have the same key
  and count as a repetition.
* Good, because the move generator does not check whether an en passant capture exists: the square
  already guarantees it.
* Neutral, because `make_move` checks the legality of the capture after every double step, and
  `from_fen` likewise drops the square when the capture is impossible, so `to_fen` may print `-`
  where the input FEN had a square.

### Confirmation

FEN unit tests: the square is kept when the capture is legal and dropped when no pawn stands next
to it or the pawn is pinned. Perft on the Chess Programming Wiki positions checks en passant
captures together with every other move.

## Pros and Cons of the Options

### Only if the en passant capture is legal

* Good, because the key and the repetition rule match FIDE.
* Bad, because a double step needs a legality check of the capture.

### If an enemy pawn stands next to the pawn

* Good, because the check is cheaper.
* Bad, because positions with a pinned pawn get different keys although their moves are the same.

### Always after a double step

* Good, because FEN matches the input string.
* Bad, because repetitions after a double step are missed, and the generator has to check whether
  the capture is possible at all.
