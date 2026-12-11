---
status: accepted
date: 2026-12-10
---

# `Move` equality compares the bits, and constructors write canonical bits

## Context and Problem Statement

[ADR 0014](0014-move-encoding.md) packs a move into 16 bits, and every bit pattern decodes to a
valid `Move`. The promotion bits mean something only for a promotion, yet the derived equality
compares all 16 bits, so two values with the same fields apart from unused promotion bits are
different moves. The constructors of `Move` always leave unused bits at 0, but the transposition
table will store moves as raw 16 bits and read them back. Does `Move` equality mean "the same
bits" or "the same fields"?

## Decision Drivers

* `is_legal` compares a move from outside the generator with the generated moves by equality.
* A move read back from the transposition table may come from another position or from a corrupt
  entry.
* Comparing moves happens in every node and must stay a single integer comparison.

## Considered Options

* Equality of the bits, with canonical bits from every constructor, as in Stockfish
* Canonical decoding: unused bits set to 0 when a move is decoded

## Decision Outcome

Chosen option: "Equality of the bits, with canonical bits from every constructor", because a value
with stray promotion bits is then just one more move that is never legal, like `a1a1`, which ADR
0014 already allows, and `is_legal` rejects it without a special case.

Every constructor of `Move` writes 0 into the bits that its kind does not use. The raw conversion
that the transposition table will need keeps the 16 bits as they are, in both directions.
Equality, hashing and `MoveList` searches compare the bits.

### Consequences

* Good, because every move the generator or a constructor produces has one encoding, so equality
  of bits is equality of moves.
* Good, because a non-canonical value from the transposition table is rejected by `is_legal` like
  any other illegal move.
* Neutral, because two values with the same fields can still differ when one was built from raw
  bits; such a value is never legal in any position.

### Confirmation

An exhaustive test over every constructor and every pair of squares checks that the unused bits
are 0. A unit test checks that a legal move with stray promotion bits is rejected by `is_legal`.

## Pros and Cons of the Options

### Equality of the bits

* Good, because equality stays one integer comparison.
* Good, because the encoding needs no separate normalization.
* Bad, because equality treats values built from raw bits literally.

### Canonical decoding

* Good, because equal fields always mean equal moves.
* Bad, because every decoded move pays for the normalization, and many bit patterns decode to the
  same move.
