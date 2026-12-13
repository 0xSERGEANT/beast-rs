---
status: accepted
date: 2026-12-13
---

# Attacks after a move in the Position API

## Context and Problem Statement

`MoveFacts::hits_king_zone` tells the search policy that a move attacks the opponent's king zone.
The design doc computes it as the attacks of the piece from its destination square intersected
with the enemy king zone (ADR 0030). The search needs the facts before it makes the move, because
the SEE threshold of the policy decides whether the quiescence search makes the move at all. The
Position API gives the attacks of a piece on the board as it is, not after a move. How does the
search learn the attacks of a piece after its move?

## Decision Drivers

* The facts of a move are known before the move is made.
* Code above the Position API sees squares only as `SquareSet`.
* The attacks are exact: a slider attacks through the square it has left, and a promotion attacks
  as the promoted piece.

## Considered Options

* `Position::attacks_after(mv)` in the Position API
* `attacks_from(mv.to())` after `make_move`

## Decision Outcome

Chosen option: "`Position::attacks_after(mv)` in the Position API", because it gives the attacks
before the move is made, at the cost of a few bitboard operations inside `beast-core`.

* `Position::attacks_after(&self, mv: Move) -> SquareSet` returns the squares that the moved
  piece, or the promoted piece, attacks from the destination of `mv` on the board after `mv`.
* The search computes `hits_king_zone` as `attacks_after(mv)` intersected with
  `king_zone(!side_to_move)`.

### Consequences

* Good, because every fact of `MoveFacts` is computed without making the move.
* Neutral, because the Position API gains one method, recorded in the changes section.

### Confirmation

A property test of `beast-core` compares `attacks_after(mv)` with `attacks_from(mv.to())` after
`make_move(mv)` for every legal move of random positions.

## Pros and Cons of the Options

### `Position::attacks_after(mv)` in the Position API

* Good, because the facts are known before the move.
* Bad, because the Position API grows by a method that only the search needs.

### `attacks_from(mv.to())` after `make_move`

* Good, because the Position API stays as it is.
* Bad, because the quiescence search would make and take back every capture it prunes, and those
  moves would count as nodes.
