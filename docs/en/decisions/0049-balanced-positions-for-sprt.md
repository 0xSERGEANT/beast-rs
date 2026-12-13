---
status: accepted
date: 2026-12-13
---

# Balanced positions for SPRT

## Context and Problem Statement

An SPRT match runs to thousands of games. The ten positions of `cargo xtask match` (ADR 0047)
would repeat hundreds of times, and repeated pairs carry little new evidence. ADR 0012 starts
matches from balanced positions without an opening book, and section 12 of the design doc needs
such a set for the arena too. Where does a large set of balanced positions come from?

## Decision Drivers

* The set is large enough that a test rarely repeats a position.
* The set can be produced again by anyone with the repository.
* No file of unclear license enters the repository.

## Considered Options

* Generate the set with `cargo xtask openings`
* Take a public opening book

## Decision Outcome

Chosen option: "Generate the set with `cargo xtask openings`", because it is reproducible from the
repository alone and needs no third-party file.

* `cargo xtask openings` builds `beast-uci` in release and plays 8 random legal half-moves from the
  start position, with a SplitMix64 generator of a fixed seed in `xtask` and `shakmaty` for the
  moves.
* It skips a position that ends the game or that it has already kept, sends the rest to the engine
  after `ucinewgame` with `go depth 8`, and keeps a position whose score is within ±50 centipawns
  and not a mate.
* It stops at 1000 positions and writes them, in the order found, to `xtask/data/sprt.epd`, one EPD
  of four fields per line; the file is committed.
* The set is generated once and not again with every heuristic, so that all tests start from the
  same positions; running the command again with the same engine gives the same file.

### Consequences

* Good, because a test of 20 000 games plays each position about ten times with each color.
* Good, because the arena can use the same set.
* Neutral, because balance is judged by the engine itself at depth 8, an approximation.

### Confirmation

A unit test checks that `xtask/data/sprt.epd` holds 1000 distinct legal positions of four fields
with legal moves; unit tests of the generator check its sequence for a seed.

## Pros and Cons of the Options

### Generate the set with `cargo xtask openings`

* Good, because it is reproducible and needs no download.
* Bad, because balance is judged by a weak engine.

### Take a public opening book

* Good, because the positions are chosen by stronger engines or by humans.
* Bad, because it is a download of a file whose license has to be checked, and the common books
  are made for strong engines.
