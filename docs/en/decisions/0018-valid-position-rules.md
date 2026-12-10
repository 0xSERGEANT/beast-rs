---
status: accepted
date: 2026-12-10
---

# One list of rules for a valid position, with a material limit

## Context and Problem Statement

`from_fen` and the invariant check after every move test different sets of rules, so a position
can pass one and fail the other. Neither limits material: a FEN with 25 white queens is accepted,
it has 257 legal moves, and `generate` panics when the 257th move does not fit into `MoveList`,
which holds 256 moves. The FIDE Laws call a position legal when it can be reached by a series of
legal moves, but that cannot be checked quickly. Which positions does `Position` accept, and how
does it stay within the capacity of `MoveList`?

## Decision Drivers

* `from_fen` never panics on any input, and no position it accepts makes another method panic.
* `MoveList` stays a fixed array: the search must not allocate in every node.
* `from_fen` and the invariant check apply the same rules.

## Considered Options

* One rule function with a material limit and a new `FenError` variant
* A `MoveList` that grows, or reports an overflow, while `from_fen` stays as it is

## Decision Outcome

Chosen option: "One rule function with a material limit", because it removes the cause: a
position with more material than a game can produce is never created, and `MoveList` keeps its
fixed capacity. Stockfish rejects such positions in the same way and keeps 256 moves as its limit.

A position is valid when it satisfies these rules, checked in this order; the first rule broken is
the error:

1. Each side has exactly one king (`FenError::Kings`). The other rules rely on it, so it comes
   first.
2. No pawn stands on the first or eighth rank (`FenError::PawnOnBackRank`).
3. For each side, pawns plus extra pieces are at most eight (`FenError::Material`, new). Extra
   pieces are queens beyond one, rooks beyond two, knights beyond two, and bishops beyond one on
   each square color: each of them needs a promotion, which uses up a pawn.
4. The side not to move is not in check (`FenError::OpponentInCheck`).
5. A castling right exists only while the king and that rook stand on their original squares
   (`FenError::Castling`).
6. An en passant square is set only as [ADR 0015](0015-en-passant-square-only-when-capture-is-legal.md)
   requires (`FenError::EnPassant`).

`from_fen` parses the six fields, builds the position, and calls the rule function; the invariant
check after every change calls the same function, followed by the checks that do not concern the
rules (the key and the checkers equal values computed from scratch, the bitboards and the mailbox
agree).

These rules are necessary conditions for a position to be reachable, not sufficient ones. A
position with an impossible check, such as a double check by two knights, passes them: the
generator handles any set of checkers correctly, and Stockfish accepts such positions as well.

### Consequences

* Good, because `from_fen` and the invariant check cannot disagree about a position.
* Good, because the 218-move position, which has the most material the rules allow, is accepted,
  and the 25-queen position is rejected with `FenError::Material`.
* Neutral, because the rules do not prove that no accepted position has more than 256 moves; a
  property test with the heaviest allowed material supports it, and `MoveList::push` still panics
  with a message if it ever happens.
* Neutral, because counting bishops per square color is stricter than Stockfish, which allows
  two bishops of any colors without a promotion.

### Confirmation

Unit tests: one test per rule with a position that breaks only that rule and expects its error,
and one with a position that breaks two rules and expects the first. Known answers: the 218-move
position gives 218 moves, the 25-queen position gives `FenError::Material`. A property test
generates positions with the heaviest material the rules allow and checks that each has at most
256 legal moves. A test shows that the invariant check fails on a position that breaks a rule.

## Pros and Cons of the Options

### One rule function with a material limit

* Good, because the cause is removed and `MoveList` stays a fixed array.
* Good, because the rules live in one place.
* Bad, because the limit is a sufficient guard only together with the property test, not by
  proof.

### A `MoveList` that grows or reports an overflow

* Good, because no limit on material is needed.
* Bad, because every node of the search pays for a check or an allocation for positions that
  cannot occur in a game.
* Bad, because `from_fen` and the invariant check would still apply different rules.
