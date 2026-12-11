---
status: accepted
date: 2026-12-10
---

# The `Captures` category keeps its name, and `is_capture_stage` names its contents

## Context and Problem Statement

By [ADR 0017](0017-contents-of-move-categories.md), `generate::<Captures>` returns every capture
and the queen promotions, so a queen promotion without a capture is in `Captures`, while
`is_capture` returns false for it. A reader who takes the name literally, or a move ordering that
scores the moves of `Captures` by the captured piece, gets these promotions wrong. The search will
also need to know, for any move, in which category the generator puts it, for example to choose
between the history of captures and the history of quiet moves. How do the name of the category and
the queries of a move fit together?

## Decision Drivers

* The name of a category and the answer of a query about the same move must not contradict each
  other without a documented reason.
* The search will borrow heuristics from Stockfish, whose generator has the same categories.
* The API of the design doc changes only through an ADR.

## Considered Options

* `Captures` kept and `is_capture_stage` added, as in Stockfish
* `Captures` renamed to `Noisy`
* `Captures` kept, with the documentation linked to ADR 0017

## Decision Outcome

Chosen option: "`Captures` kept and `is_capture_stage` added", because Stockfish solves the same
mismatch in the same way (`CAPTURES` and `Position::capture_stage`), its search chooses between
the capture and quiet histories with `capture_stage`, and our search will need that query anyway.

`Position::is_capture_stage(&self, mv: Move) -> bool` is true when `mv` captures, en passant and
captures that promote included, or promotes to a queen. For a legal `mv` it is true exactly when
`generate::<Captures>` returns `mv`. Like the other queries of
[ADR 0021](0021-undo-record-and-misuse-checks.md), it expects a legal move. `is_capture` keeps its
literal meaning: the move takes a piece.

### Consequences

* Good, because the mismatch between the category and `is_capture` has a named query with a
  testable definition.
* Good, because heuristics borrowed from Stockfish keep their structure and names.
* Neutral, because the design doc API gains one method, recorded in its changes section.
* Bad, because the name `Captures` still does not say that it holds quiet queen promotions; the
  doc comment of `Captures` points to `is_capture_stage`.

### Confirmation

A property test over random games checks, for every legal move, that `is_capture_stage` is true
exactly when the move is in `generate::<Captures>`; unit tests cover a quiet queen promotion, a
quiet underpromotion, a capturing underpromotion and en passant.

## Pros and Cons of the Options

### `Captures` kept and `is_capture_stage` added

* Good, because the generator and the query share one definition.
* Good, because the names match Stockfish.
* Bad, because the category name stays narrower than its contents.

### `Captures` renamed to `Noisy`

* Good, because the name matches the contents.
* Bad, because the search still needs a query for the category of a move.
* Bad, because the names no longer match Stockfish, whose search we borrow from.

### `Captures` kept with linked documentation

* Good, because nothing changes in the API.
* Bad, because the search would have to rebuild the category of a move from `is_capture` and the
  promotion piece in every place it needs it.
