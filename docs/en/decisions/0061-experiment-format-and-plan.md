---
status: accepted
date: 2026-12-14
---

# Experiment format and plan

## Context and Problem Statement

Section 12 of the design doc lists the experiments E1 to E3, their configurations, opponents and
games, and says that `plan` reads an experiment from TOML and produces the configurations: the
profiles, the limits and the seeds. It does not give the format, the positions, the time control,
how a profile reaches the engine, or the levels of Stockfish, which it chooses only after the
strength of the engine is measured. What does an experiment file hold, and what does `plan` write?

## Decision Drivers

* Every configuration of an experiment plays the same positions, each twice with the colors
  swapped.
* The time control is the one of section 12, about 50 ms per move, for both engines.
* A value that the experiments are still to measure is marked as temporary, not left out.

## Considered Options

* A fixed time per move, `st=0.05`
* The time control of SPRT, `tc=8+0.08`

## Decision Outcome

Chosen option: "A fixed time per move, `st=0.05`", because it gives both engines exactly the
50 ms per move of section 12, whatever clock either would keep.

* An experiment file holds `name`, `question`, `games` per match (even), `positions`, `seed`,
  `concurrency`, `movetime_ms` and `timemargin_ms`, a list `[[configuration]]` and a list
  `[[opponent]]`. A configuration has a `name` and either `level` (`StyleProfile::at_level`) or
  `only` and `level` (`StyleProfile::only`); an opponent has a `name` and either `level`, the same
  engine at that level, or `stockfish_elo`. Every key is required where it applies, and an unknown
  key is an error. Relative paths are relative to the current directory, the workspace root of
  `cargo xtask experiment`.
* Every configuration plays every opponent: a match of `games` games, `games / 2` positions in the
  order of the file from the first, each twice with the colors swapped (`-games 2 -repeat`), and
  `-srand` set to `seed`. The positions are the balanced positions of ADR 0049,
  `xtask/data/sprt.epd`.
* Both engines get `st` of `movetime_ms`, 50, and `timemargin` of `timemargin_ms`, 100, so a search
  that ends a few milliseconds late does not lose on time; `concurrency` is 8.
* `plan` writes `target/arena/<name>/plan.toml`, every match with its configuration, opponent,
  games, seed and the paths of its profiles and its PGN, and `profiles/<name>.toml`, the profile of
  every configuration and every opponent of the engine. `run` passes a profile to the engine as
  `option.StyleFile`, the neutral opponent included.
* Stockfish comes from the environment variable `STOCKFISH` and plays with `UCI_LimitStrength=true`,
  without which `UCI_Elo` does nothing, `UCI_Elo` of the opponent, `Threads=1` and `Hash=16`.
* `crates/beast-arena/experiments/` holds `e1.toml` (levels 0.25, 0.5, 0.75 and 1.0 against level
  0, 2000 games each), `e2.toml` (each of the six components alone at level 1.0 against level 0,
  1000 games each) and `e3.toml` (levels 0 and 1.0 against Stockfish at three levels, 1000 games
  each), 20 000 games in all. The Stockfish levels of `e3.toml`, 1320, 1600 and 2000, are
  temporary, and a comment in the file says so: the experiments measure the actual strength of
  each level at 50 ms per move and choose the levels.

### Consequences

* Good, because each configuration is compared with its opponent on the same positions.
* Good, because the plan records everything a run needs, so it can be read before any game.
* Neutral, because E1 uses all 1000 positions and E2 and E3 the first 500.
* Bad, because a fixed time per move does not test the time management of the engine.

### Confirmation

Unit tests read the three experiment files, check the configurations and opponents against the
table of section 12 and the 20 000 games, refuse an unknown key, an odd number of games and an
`only` that names no component, and check the plan and the fastchess arguments of a match.

## Pros and Cons of the Options

### A fixed time per move, `st=0.05`

* Good, because both engines get the same time on every move, as section 12 assumes.
* Bad, because a slow move loses the game by the margin rather than costing time later.

### The time control of SPRT, `tc=8+0.08`

* Good, because the engine plays the clock it plays in SPRT.
* Bad, because Stockfish would spend that clock in its own way, not 50 ms per move.
