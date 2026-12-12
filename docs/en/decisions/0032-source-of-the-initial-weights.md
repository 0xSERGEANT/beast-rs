---
status: accepted
date: 2026-12-12
---

# Source of the initial evaluation weights

## Context and Problem Statement

The classical evaluation needs a value for every weight before the first game: piece values, a
piece-square table for each piece type in the middlegame and the endgame, and the weights of
mobility, pawn structure, king safety and tempo. The design doc names the terms but no values,
and leaves weight tuning by Texel's method as a nice-to-have. The aggression profiles scale these
weights, so a poor baseline would distort every experiment. Where do the initial weights come
from?

## Decision Drivers

* The baseline plays sound chess before any tuning of our own.
* Every weight is a middlegame and endgame pair, as `TaperedScore` requires.
* The origin of each value is written down.

## Considered Options

* PeSTO's tables
* The Simplified Evaluation Function
* Weights chosen by hand

## Decision Outcome

Chosen option: "PeSTO's tables" for the piece values and the piece-square tables, because they
give a middlegame and an endgame value for every piece and square, and their author tuned them
with Texel's method, so they are a tested baseline that already has the tapered form.

* The piece values and the twelve piece-square tables come from the page "PeSTO's Evaluation
  Function" of the Chess Programming Wiki, by Ronald Friederich. `default.toml` names the page
  and its author.
* The tables in `default.toml` are written as eight rows from rank 8 to rank 1, seen from White,
  as on that page, so the file reads like a board; Black uses the same table mirrored.
* PeSTO has no bishop pair, mobility, pawn structure, king safety or tempo terms. Their initial
  weights are small values chosen by hand, each with a comment in `default.toml` that says so.
  Tuning them is part of the Texel tuning that the design doc leaves as a nice-to-have.

### Consequences

* Good, because material and placement start from values tuned on many games.
* Neutral, because PeSTO was tuned without the other terms, so adding them shifts the balance a
  little until the weights are tuned together.
* Bad, because the page states no license for the tables, while the wiki as a whole is under
  CC BY-SA 3.0; the tables are credited to their author and the page in `default.toml`.

### Confirmation

`default.toml` names the source of the piece values and the tables, and a unit test checks a few
of its values against the page: the middlegame and endgame value of each piece.

## Pros and Cons of the Options

### PeSTO's tables

* Good, because the values are tapered and tuned.
* Bad, because they cover only material and placement.

### The Simplified Evaluation Function

* Good, because it is short and well known.
* Bad, because it has one value per piece and square, so the endgame values would have to be
  invented.

### Weights chosen by hand

* Good, because every value is our own.
* Bad, because untuned values make a weak baseline for the experiments.
