---
status: accepted
date: 2026-12-13
---

# UCI parser and session

## Context and Problem Statement

Section 11 of the design doc makes `beast_uci::parser` a pure function from a protocol line to a
`Command`, which is a fuzzing target, and `beast_uci::session` the loop that reads stdin, calls
`Engine` and prints `info` and `bestmove`. ADR 0019 leaves the repair of the FEN forms that GUIs
write against the standard to the UCI layer, and ADR 0020 leaves it to handle `0000`. The design
doc does not say what the parser does with words it does not know, which FEN forms are repaired,
what the session prints, or how it answers `isready` while a search runs. How do the parser and
the session work?

No other options were considered: the parser follows the UCI description of April 2006
(ADR 0027), and the session uses the threads that a blocking read of stdin requires.

## Decision Drivers

* The parser never panics, whatever the line.
* The engine answers `isready` and `stop` while it searches.
* The leniency towards GUIs stays in the UCI layer (ADR 0019).

## Considered Options

* The rules below

## Decision Outcome

Chosen option: "The rules below", because they are the UCI description made exact where it leaves
a choice.

* `parse(line: &str) -> Option<Command>` splits the line on whitespace. As the UCI description
  asks, words before a known command are skipped, and unknown words inside one are ignored; a line
  without a known command gives `None`. A value that does not parse as the number `go` or
  `setoption` expects is ignored with its name.
* `Command` has the variants `Uci`, `Debug`, `IsReady`, `SetOption { name, value }`, `Register`,
  `UciNewGame`, `Position { fen, moves }`, `Go(GoParams)`, `Stop`, `PonderHit` and `Quit`. The
  parser checks neither the FEN nor the moves; the engine does.
* Before the engine reads a FEN, the UCI layer repairs exactly two forms: a FEN of four fields gets
  `0 1`, one of five fields gets `1`, and a fullmove number `0` becomes `1`. Anything else reaches
  `from_fen` as it is.
* `0000` among the moves of `position` is an error like any illegal move: the engine then has no
  position (ADR 0043).
* `uci` prints `id name beast-rs <version>`, `id author the beast-rs authors`, one `option` line
  per option and `uciok`. Each completed iteration prints
  `info depth D score cp X|mate N nodes N nps N time T pv M…`, and the end of a search prints
  `bestmove M [ponder M]`, or `bestmove 0000` without a move. Every error is an
  `info string` line.
* A reader thread sends each line of stdin to one channel, and each search sends its reports and
  its end to the same channel, so the session handles one event at a time. `isready` is answered
  at once, even during a search; a `go` during a search is ignored with an `info string`; `quit`
  stops the search and waits for it before it exits. `debug` and `register` are read and do
  nothing.

### Consequences

* Good, because the fuzz target checks a parser that has no engine in it.
* Good, because the session prints in the order the events happen, and a node-limited session
  prints the same lines every time but for `time` and `nps`.
* Neutral, because the author line names the project and not a person.

### Confirmation

Unit tests of the parser for every command and its forms, the skipped words and the repaired FEN;
the fuzz target `uci_command` runs in `cargo xtask fuzz-smoke`; the session tests of ADR 0046.
