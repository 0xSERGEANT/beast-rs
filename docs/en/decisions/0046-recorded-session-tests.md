---
status: accepted
date: 2026-12-13
---

# Recorded session tests

## Context and Problem Statement

Section 13 of the design doc tests layer 6 with recorded node-limited sessions whose output must
match, without the time and speed fields. The session answers on several threads (ADR 0045), so
a test that writes all its input at once would see `readyok` or `bestmove` in an order that
depends on timing. How are the sessions recorded, run and compared?

No other options were considered: a test that waits for the end of each search is the one way to
make the order of the output depend on the input alone.

## Decision Drivers

* A session test fails only when the engine's answers change.
* A session is a plain text file that a reader understands without the code.

## Considered Options

* The format and runner below

## Decision Outcome

Chosen option: "The format and runner below", because it keeps a session readable and its output
deterministic.

* Each session is a file in `crates/beast-uci/tests/sessions/`. A line `> text` is a line sent to
  the engine; a line `< text` is a line the engine must print; empty lines and lines starting with
  `#` are comments.
* The runner drives the session in the same process through its reader and writer. After each
  `go` it waits for `bestmove` before it sends the next line, so every answer has a fixed place.
* Before the comparison the runner removes the values of `time` and `nps` from `info` lines; every
  other field, the node counts included, must match exactly.
* Every `go` in a session is node- or depth-limited, through `go nodes`, `go depth` or the option
  `NodesPerMove`.

### Consequences

* Good, because a change of the search shows up as a changed line of a session, which the diff of
  the file explains.
* Neutral, because a change that is meant to change the search also changes the recorded node
  counts, which are then recorded again.

### Confirmation

The sessions cover `uci`, `isready`, `ucinewgame`, positions from `startpos` and from FEN with
moves, the repaired FEN forms, a `position` that fails followed by `bestmove 0000`, a mated and a
stalemated root, `go nodes`, `go depth` and `NodesPerMove`; a session whose expected output is
changed makes the test fail.
