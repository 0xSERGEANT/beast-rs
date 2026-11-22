---
status: accepted
date: 2026-10-20
decision-makers: 0xSERGEANT
---

# `Move` encoding in 16 bits

## Context and Problem Statement

The design doc defines `Move` as a packed `u16` with the operations `from()`, `to()`,
`promotion()`, `kind()`, `to_uci()`, and four move kinds in `MoveKind`: normal, en passant,
castling, promotion. Whether a move captures is decided by the position: `is_capture(mv)` and
`captured_piece(mv)` belong to the Position API. The design doc does not fix the bit layout, yet
the transposition table, killer moves, `MoveList`, and the conversion to UCI notation all depend on
it. How should a move be laid out in 16 bits?

The decision was made while implementing the domain types in `beast-core` and recorded right after.

## Decision Drivers

* A move fits in a `u16`.
* Every bit pattern decodes to a valid move: transposition table moves and killer moves also reach
  other positions.
* A move holds no information that can contradict the board.
* UCI notation follows directly from the fields of the move.

## Considered Options

* From (6 bits), to (6 bits), `MoveKind` (2 bits), promotion piece (2 bits); castling as the king's
  move
* 4-bit flags with a separate capture bit and the promotion piece inside the flags
* Castling as the king capturing its own rook

## Decision Outcome

Chosen option: "From, to, `MoveKind`, promotion piece; castling as the king's move", because it
fits in a `u16` with every bit pattern valid, does not duplicate capture information the position
already has, and castling is written in UCI like any other move (`e1g1`).

### Consequences

* Good, because every `u16` value decodes to a valid `Move`, so a transposition table move or a
  killer move cannot be corrupt, only illegal in the current position.
* Good, because the position decides captures, and a killer move applied in another position
  carries no stale capture flag.
* Good, because `to_uci` is the origin square, the destination square, and the promotion letter.
* Neutral, because Chess960, which would need castling as a rook capture, is out of scope.

### Confirmation

An exhaustive test in `beast-core`: for every pair of squares, every move kind, and every promotion
piece, encoding and decoding give back the same fields.

## Pros and Cons of the Options

### From, to, `MoveKind`, promotion piece; castling as the king's move

* Good, because every bit pattern is valid.
* Good, because the move does not duplicate the board state.
* Good, because UCI notation follows directly.

### 4-bit flags with a separate capture bit

* Good, because `is_capture` does not need to look at the board.
* Bad, because the capture flag can contradict the board when the move is applied in another
  position.
* Bad, because four flag bits need a table of allowed combinations.

### Castling as the king capturing its own rook

* Good, because it also works for Chess960.
* Bad, because castling has to be re-encoded for UCI.
