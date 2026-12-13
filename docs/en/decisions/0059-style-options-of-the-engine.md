---
status: accepted
date: 2026-12-13
---

# Style options of the engine

## Context and Problem Statement

The style study needs the GUI or the arena to set the style of the engine: one
aggression level for the main matches and a whole profile for ablation. ADR 0044 has only integer
options, and the design doc does not name the options, their ranges, how they interact, or what
happens to the tables when the style changes. Which options set the style, and how?

No other options were considered: one option for the axis of section 10 and one for a profile in
the format of ADR 0058 are the two ways of choosing a style the design doc describes.

## Decision Drivers

* A GUI sets the main axis with one number.
* Any profile, ablation profiles included, can be set without a new build.
* The default engine is the classical engine.

## Considered Options

* The options below

## Decision Outcome

Chosen option: "The options below", because they map one to one on `at_level` and on a profile
file.

* `Aggression`, a `spin` from 0 to 100, default 0, sets the profile `at_level(value / 100)`.
* `StyleFile`, a `string`, default empty, sets the profile read from that file. An empty value goes
  back to the profile of the current `Aggression`.
* The option set last decides the profile. A file that cannot be read or parsed is refused with an
  `info string` naming the file and the reason, and the profile stays as it was.
* A new profile changes the evaluation, so the engine clears its tables, as `ucinewgame` does.
* The options module of ADR 0044 gains `string` options beside `spin` options, and `uci` lists the
  two new options after `Hash` and `NodesPerMove`.

### Consequences

* Good, because the arena sets a level or a profile through the protocol alone.
* Neutral, because the handshake of the recorded sessions lists two more options.
* Neutral, because a change of style costs the tables.

### Confirmation

Unit tests of the options cover both options, their bounds, the empty file name, and a missing
or invalid file; a recorded session sets each option and checks the `info string` of a bad file.
