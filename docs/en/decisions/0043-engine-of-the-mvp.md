---
status: accepted
date: 2026-12-13
---

# Engine of the MVP

## Context and Problem Statement

Section 11 of the design doc makes `beast-engine` the composition root: `Engine` holds the
position, the searcher, the book and the options, and `EngineConfig` carries a `StyleProfile`, a
`BookMode`, a `TimePolicy` and the hash size. `beast-style` does not exist yet, and the book is
nice to have (section 2). The design doc does not say how the searcher reaches the search thread
and comes back, or what the engine does with a `position` command it cannot apply, after which
the GUI believes in a position the engine does not have. What does `Engine` hold in the MVP, and
how does it behave?

## Decision Drivers

* The engine never answers with a move of a position other than the one the GUI sent.
* The search stays single-threaded and reproducible (ADR 0010).
* The fields that need `beast-style` or a book arrive with them, without stubs.

## Considered Options

* After a failed `position`, the engine has no position
* After a failed `position`, the engine keeps the previous position
* After a failed `position`, the engine keeps the moves before the first bad one

## Decision Outcome

Chosen option: "After a failed `position`, the engine has no position", because it is the only
option under which a `go` never searches a position the GUI does not have.

* `EngineConfig { time: TimePolicy, hash_mb: usize }`. The fields `style` and `book` of section 11
  are added with `beast-style` and the book.
* `Engine` composes `Searcher<ClassicalEval, ClassicalPolicy>` with the default weights.
  `StylePolicy` replaces `ClassicalPolicy` with `beast-style`.
* The searcher lives in an `Arc<Mutex<_>>`. `go` starts one thread, which holds the lock for the
  whole search, and returns a `SearchHandle` whose `join` returns the `SearchResult`. `stop` sets
  an `Arc<AtomicBool>` that the search reads. `set_option` and `new_game` take the lock, so they
  wait for a running search.
* `set_position(fen, moves)` is atomic: it builds the position from the FEN, or the start
  position without one, and plays every move with `parse_uci_move`. On the first error it returns
  a `PositionError` (`Fen(FenError)` or `Move { index, error }`), and the engine has no position
  until the next successful `set_position`.
* `go` without a position finishes at once with `best: None`, as a root without legal moves does;
  the UCI layer prints `bestmove 0000` for both.
* `new_game` clears the search tables (`Searcher::clear`); `set_option` returns an `OptionError`
  (`UnknownName` or `InvalidValue`).

### Consequences

* Good, because a broken `position` costs at most one `bestmove 0000`, which the GUI sees as a
  failure of the engine, never an illegal move in its own position.
* Good, because the search thread owns nothing beyond one search, so the engine stays as
  reproducible as the searcher.
* Neutral, because `EngineConfig` and `Engine` grow by fields that section 11 already names.

### Confirmation

Unit tests of `beast-engine`: a FEN or a move that fails leaves no position, and `go` then returns
`best: None`; a good `set_position` after it restores play; `stop` ends an infinite search;
`new_game` makes a node-limited search repeat its result.

## Pros and Cons of the Options

### After a failed `position`, the engine has no position

* Good, because the engine never searches a position the GUI does not have.
* Bad, because one bad command costs the game, where a lenient engine might have guessed right.

### After a failed `position`, the engine keeps the previous position

* Good, because a stray command does not stop the engine.
* Bad, because the next `go` answers a move of the old position, which may be illegal in the new
  one.

### After a failed `position`, the engine keeps the moves before the first bad one

* Good, because it is what Stockfish does, and an engine that tolerates bad moves keeps playing.
* Bad, because the position then lags behind the GUI's by at least one move, and so does the
  answer.
