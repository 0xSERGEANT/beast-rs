---
status: accepted
date: 2026-11-23
decision-makers: 0xSERGEANT
---

# Contents of the move generation categories

## Context and Problem Statement

[ADR 0006](0006-legal-move-generation-by-category.md) splits legal moves into the categories
`Captures`, `Quiets`, `Evasions`, and `All`, but does not say where a promotion without a capture
belongs or what `Captures` and `Quiets` return when the side to move is in check. Quiescence search
goes through `Captures` only, so this decides which moves it sees. What exactly does each category
hold?

## Considered Options

* Queen promotions in `Captures`, weaker promotions without a capture in `Quiets`
* Every promotion in `Captures`
* `Captures` holds only moves that take a piece; promotions without a capture go to `Quiets`

## Decision Outcome

Chosen option: "Queen promotions in `Captures`, weaker promotions without a capture in `Quiets`",
because a queen promotion changes the material as much as a capture and quiescence search has to
see it, while weaker promotions without a capture are almost never the best move and would only
widen quiescence search.

### Consequences

* Good, because the categories do not overlap, and `Captures` together with `Quiets` give exactly
  `All` in every position, in check as well: both return legal moves only.
* Good, because every capture, en passant and captures that promote to any piece included, belongs
  to `Captures`.
* Neutral, because `Evasions` returns every legal move and is called only in check, which a
  `debug_assert!` checks; in check, `All` gives the same moves as `Evasions`.

### Confirmation

Unit tests: on positions with captures, promotions, and check, `Captures` and `Quiets` do not
overlap and together give `All`, and in check `Evasions` gives `All`. Perft counts moves through
`All`.

## Pros and Cons of the Options

### Queen promotions in `Captures`

* Good, because quiescence search sees the strongest promotions.
* Good, because weaker promotions do not widen quiescence search.

### Every promotion in `Captures`

* Bad, because quiescence search goes through three more moves for every promotion, although these
  moves are almost never the best.

### Only moves that take a piece

* Good, because the name of the category matches its contents literally.
* Bad, because quiescence search does not see queen promotions without a capture.
