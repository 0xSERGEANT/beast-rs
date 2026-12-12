---
status: accepted
date: 2026-12-12
---

# Definitions of the evaluation terms

## Context and Problem Statement

Section 8 of the design doc lists the terms of the classical evaluation: material with the bishop
pair, piece-square tables, mobility over safe squares, isolated, doubled and passed pawns, the
attack on the king zone and the pawn shield, and tempo. It does not say which squares are safe,
when a pawn counts as passed, which pawns shield the king, or how the terms add up to a score. The
symmetry test and the unit tests of each term need exact definitions. How is each term defined?

No other options were considered: each definition below is the usual meaning of the term in the
chess programming literature, stated in terms of the Position API and `SquareSet`.

## Decision Drivers

* Every term reads the position only through the Position API and `SquareSet`.
* Every term is symmetric: a position and its mirror get opposite contributions per color.
* Every weight is a `TaperedScore`.

## Considered Options

* The definitions below

## Decision Outcome

Chosen option: "The definitions below", because they are what the terms of section 8 mean, and
each can be computed and tested on its own.

* **Material**: the value of each piece but the king, and a bonus for a side with two or more
  bishops.
* **Piece-square tables**: the value of each piece on its square, from the table of its kind; the
  table of Black is the table of White mirrored.
* **Mobility**: for each knight, bishop, rook and queen, the squares it attacks that hold no piece
  of its own side and are not attacked by an enemy pawn, times a weight per piece kind. Pins are
  not taken into account.
* **Isolated pawn**: a pawn with no pawn of its side on the adjacent files; a penalty per pawn.
* **Doubled pawn**: a pawn with a pawn of its side ahead on the same file; a penalty per such
  pawn.
* **Passed pawn**: a pawn with no enemy pawn ahead on its own or the adjacent files; a bonus that
  depends on its rank, counted from its own side, one weight for each of ranks 2 to 7.
* **Attack on the king zone**: for each enemy knight, bishop, rook and queen, the squares of the
  king zone of ADR 0030 that it attacks, times a weight per piece kind.
* **Pawn shield**: the pawns of the king's side on the king's file and the adjacent files, one or
  two ranks ahead of the king; one weight for the first rank ahead and one for the second.
* **Tempo**: a bonus for the side to move.
* **The score**: the sum of the terms of White minus the sum of the terms of Black, plus the
  tempo of the side to move, blended by `TaperedScore::taper` with `Position::game_phase`, and
  negated when Black is to move, so it is from the side to move's perspective.
* `EvalTrace` holds one `TaperedScore` per term and color, and the tempo under the color to move,
  so the score is computed from the trace.

### Consequences

* Good, because each term has a unit test against its definition, and the symmetry test applies
  to each term on its own.
* Neutral, because mobility ignores pins and king safety counts attacked squares linearly; a
  finer model is a change of these definitions.

### Confirmation

Unit tests of `beast-eval` check each term on positions chosen for it, and a property test checks
that every term of `EvalTrace` swaps colors on the mirrored position.
