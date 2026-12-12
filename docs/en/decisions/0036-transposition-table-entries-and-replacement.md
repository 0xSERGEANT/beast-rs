---
status: accepted
date: 2026-12-13
---

# Transposition table entries and replacement

## Context and Problem Statement

Section 9 of the design doc asks for a transposition table with compressed entries, a replacement
that prefers greater depth, and mate scores adjusted by ply. `Searcher::new` takes the size in
megabytes. The design doc does not say what an entry holds, how a key finds its slot, when an
entry is replaced, or what protects the search from a move of another position that shares the
slot. How is the transposition table laid out?

No other options were considered: the layout below is the usual single-entry table of classical
engines, with only the fields the search reads, and it needs no `unsafe` code.

## Decision Drivers

* An entry is small, so a table of a few megabytes holds many positions.
* A wrong entry may cost strength, never legality: the search never plays a move that is not
  legal.
* A cleared table makes the search reproducible (ADR 0010).

## Considered Options

* A single-entry table of 12-byte entries with generations

## Decision Outcome

Chosen option: "A single-entry table of 12-byte entries with generations", because it holds every
field the search uses and needs nothing beyond safe Rust.

* An entry holds 32 bits of the key to check, the move (16 bits), the score as an `i16`
  (ADR 0013), the depth as a `u8`, the bound (exact, lower or upper; 2 bits) and the generation
  (6 bits): 12 bytes with alignment.
* The table has the largest power of two of entries that fits in the given megabytes; the low
  bits of `Key::get` pick the slot, and the high 32 bits are the check.
* A slot is replaced when it is empty, when its entry is of an older generation, when it holds the
  same key, or when the new depth is at least the stored one. The generation grows with every
  call of `search`, and `clear` empties the table and resets it.
* A mate score is stored as the distance from the position and read back as the distance from the
  root, by adding and subtracting the ply.
* The move of an entry is used only after `Position::is_legal` accepts it, because 32 bits of the
  key can match another position.

### Consequences

* Good, because a table of 16 MB holds more than a million entries.
* Good, because a collision of keys cannot make the search play an illegal move.
* Neutral, because one entry per slot loses some entries that a bucket of several would keep.

### Confirmation

Unit tests of the table: a stored entry is found under its key and not under a key that differs
in the checked bits; the replacement rules above; a mate score read at another ply is adjusted;
`clear` leaves no entry; the size is a power of two that fits.
