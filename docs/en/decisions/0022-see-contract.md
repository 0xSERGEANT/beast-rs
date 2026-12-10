---
status: accepted
date: 2026-12-10
---

# What `see_ge` computes

## Context and Problem Statement

[ADR 0007](0007-see-in-beast-core.md) puts SEE into `beast-core` but does not say what exactly it
computes. The doc comment of `see_ge` says a pinned piece is left out while its own pinner is on
the board, while the code leaves out every pinned piece of a side while any pinner of that side's
king is on the board. Special moves count as an exchange worth 0, which no document records, and
nothing says what `see_ge` means for a move that captures nothing. What does `see_ge` compute?

## Decision Drivers

* The search, the style policy and `beast-arena` read the same answer, so it must be defined.
* SEE is a heuristic that is asked in almost every node; it must stay cheap.
* Stockfish has tuned and tested its version of these choices over many games.

## Considered Options

* Pins per side, as in Stockfish
* Pins per piece
* Every special move worth 0, as in Stockfish
* En passant as an ordinary pawn capture, castling and promotions worth 0

## Decision Outcome

Chosen options: "Pins per side" and "Every special move worth 0", because both are what Stockfish
does and what the code already does, both keep SEE as cheap as it is, and the more precise variants
change the answer in rare positions only.

`see_ge(mv, threshold)` is true when the exchange that `mv` starts on its destination square wins
at least `threshold` centipawns for the side to move, with the values of `PieceKind::value_hint`:

* After `mv`, the sides capture on the destination square in turn, each with its least valuable
  attacker, and either side may stop when going on would lose material.
* Sliders behind a capturing piece join in when the piece leaves (x-rays).
* The king captures only when the other side has no attacker left.
* While a piece that pins a piece of a side to its king is still on the board, no pinned piece of
  that side takes part, whichever piece it is pinned by. Pins are taken from the position before
  `mv`; a pinner leaves the board when it is captured in the exchange.
* Castling, en passant and promotions are an exchange worth 0: `see_ge` returns
  `threshold <= 0`.
* For a move that captures nothing, the first capture gains 0, so `see_ge(mv, 0)` tells whether the
  piece can stand on its destination square without losing material.

The doc comment of `see_ge` is corrected to say that pins work per side.

### Consequences

* Good, because the answer is defined precisely enough to test against an independent oracle.
* Good, because the search can borrow thresholds and margins from Stockfish, which computes the
  same thing.
* Neutral, because a pinned piece is also left out when it could capture along its pin line, or
  when another pinner than its own is still on the board; SEE is an estimate either way.
* Neutral, because an en passant capture that wins or loses material reads as an even exchange.

### Confirmation

A property test compares `see_ge` with a slow exchange search that plays the captures on the
destination square with `make_move`, on random positions with no pins, no check and the
destination square off the first and eighth ranks, where the two must agree for every threshold.
Known-answer tests cover an x-ray behind a pawn, a king that does not recapture onto a defended
square, a pinned attacker of the side to move, a pinned piece that recaptures after its pinner is
taken, a pin by another piece than the pinner of the excluded one, every special move, and a move
that captures nothing.

## Pros and Cons of the Options

### Pins per side

* Good, because it needs only the blockers and pinners the position already computes.
* Bad, because it also leaves out pinned pieces whose own pinner is gone.

### Pins per piece

* Good, because a pinned piece returns as soon as its own pinner is captured.
* Bad, because each pinned piece needs its pinner found, in every call.

### Every special move worth 0

* Good, because only normal moves need the exchange.
* Neutral, because castling never captures, and a promotion would need a model of the piece that
  stands on the square after it.

### En passant as an ordinary pawn capture

* Good, because en passant exchanges are valued like other pawn captures.
* Bad, because the captured pawn stands off the destination square, which the exchange code has to
  handle, for moves that rarely change a search.
