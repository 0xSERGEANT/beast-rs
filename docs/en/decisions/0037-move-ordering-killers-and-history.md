---
status: accepted
date: 2026-12-13
---

# Move ordering, killer moves and history

## Context and Problem Statement

Section 9 of the design doc orders the moves as: the transposition table move, good captures by
MVV-LVA with SEE at least zero, killer moves, quiet moves by history, bad captures. It does not
say which moves count as captures, how ties in MVV-LVA are broken, how many killer moves a ply
keeps, or how the history is indexed and updated. How does `MovePicker` order the moves, and how
are the tables kept?

No other options were considered: the rules below are the usual ones of classical engines, and
they use only what the Position API already gives.

## Decision Drivers

* Every legal move is yielded exactly once.
* The order depends only on the position and the search tables, so it is reproducible.
* History values stay bounded however long the search runs.

## Considered Options

* The stages and tables below

## Decision Outcome

Chosen option: "The stages and tables below", because they follow the order of the design doc and
make each of its stages exact.

* The stages are:
  1. the transposition table move, when it is legal;
  2. the moves of `generate::<Captures>` (captures and queen promotions, ADR 0017) for which
     `see_ge(mv, 0)` holds, by MVV-LVA: the value of the captured piece first, the lighter
     capturing piece on a tie, with a promotion counting the promoted piece as gained;
  3. the two killer moves of the ply, when they are legal quiet moves;
  4. the other quiet moves, by history;
  5. the captures that failed SEE, by MVV-LVA.
* A move yielded by an earlier stage is skipped in a later one.
* Killer moves: two per ply, quiet moves only; a quiet move that causes a cutoff becomes the first
  killer, and the old first becomes the second.
* History: a table by color, origin and destination. A quiet move that causes a cutoff at `depth`
  gets a bonus of `depth²`, and every quiet move searched before it at that node gets the same
  penalty. Each update `h += b - h * |b| / 16384` keeps the values within ±16384.
* `Searcher::clear` empties both tables; a new search keeps the history and clears the killers.

### Consequences

* Good, because the transposition table move is tried first without a move generation.
* Neutral, because the killers and history only change the order of quiet moves, never which
  moves are searched.

### Confirmation

Unit tests of `MovePicker`: on positions chosen for it, every legal move comes once and in the
order of the stages; tests of the tables check the killer shift, the bonus, the penalty and the
bound.
