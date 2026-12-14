---
status: accepted
date: 2026-12-14
---

# Stockfish levels of E3

## Context and Problem Statement

Section 12 of the design doc has E3 play levels 0 and 1.0 against Stockfish limited by `UCI_Elo`
at three levels, chosen after the strength of the engine is measured so that the opponents are
close to it. Its nominal levels are calibrated for longer time controls, so the actual strength of
each level at 50 ms per move is measured with separate matches. ADR 0061 put temporary levels of
1320, 1600 and 2000 in `e3.toml`. Which three levels does E3 play?

## Decision Drivers

* The opponents span the strength of the engine: one weaker, one even, one stronger.
* A level is measured, not taken at its nominal value: level 0 plays it 400 games with
  `UCI_LimitStrength=true` on the first 200 positions of `xtask/data/sprt.epd` at 50 ms per move,
  as in E3.
* The rule is fixed before the matches, and a level is taken from those measured, not
  interpolated.

## Considered Options

* The levels nearest to +200, 0 and −200 Elo from level 0
* The levels nearest to +100, 0 and −100 Elo from level 0

## Decision Outcome

Chosen option: "The levels nearest to +200, 0 and −200 Elo from level 0", because it spreads the
opponents over 400 Elo around the engine, so the effect of aggression is compared against a weaker,
an even and a stronger one.

* E3 plays Stockfish at `UCI_Elo` 2100, 2500 and 2650, against which level 0 scores +201.4, 0.0
  and −246.3 Elo. `crates/beast-arena/experiments/e3.toml` holds them in place of the temporary
  levels.
* `crates/beast-arena/experiments/stockfish.toml` measured the levels across the range of
  Stockfish, from its lowest, 1320, and `stockfish-fine.toml` those around the two levels that the
  first one puts near +200 and −200. Level 0 against each, 200 pairs and none left out, the Elo of
  level 0:

| `UCI_Elo` | Pairs LL · LD · DD/WL · WD · WW | Score | Elo of level 0 [95% interval] | Decisive | Plies |
| --- | --- | --- | --- | --- | --- |
| 1320 | 0 · 0 · 1 · 0 · 199 | 0.998 | +1040.4 [+851.3, +inf] | 1.000 | 50.0 |
| 1600 | 1 · 2 · 17 · 5 · 175 | 0.939 | +474.2 [+412.5, +564.4] | 0.983 | 65.0 |
| 1900 | 4 · 3 · 38 · 10 · 145 | 0.861 | +317.2 [+272.2, +372.5] | 0.968 | 80.0 |
| 2100 | 9 · 3 · 67 · 12 · 109 | 0.761 | +201.4 [+165.0, +242.4] | 0.953 | 96.3 |
| 2150 | 9 · 3 · 65 · 15 · 108 | 0.763 | +202.6 [+166.3, +243.5] | 0.955 | 97.7 |
| 2200 | 12 · 4 · 73 · 19 · 92 | 0.719 | +163.0 [+128.8, +200.4] | 0.943 | 102.5 |
| 2500 | 39 · 16 · 90 · 16 · 39 | 0.500 | 0.0 [−31.7, +31.7] | 0.915 | 120.6 |
| 2600 | 74 · 17 · 78 · 17 · 14 | 0.350 | −107.5 [−141.8, −75.2] | 0.910 | 133.8 |
| 2650 | 119 · 17 · 56 · 5 · 3 | 0.195 | −246.3 [−289.0, −209.2] | 0.945 | 134.1 |
| 2800 | 169 · 12 · 18 · 0 · 1 | 0.065 | −463.2 [−542.3, −406.7] | 0.970 | 129.9 |

* The matches ran with `cargo xtask experiment` on each file, the engine of commit `c5edd3d`,
  Stockfish 17.1 of the Debian package `stockfish` 17-1, fastchess 1.8.3, eight games at once on
  16 logical CPUs, in 25 and 21 minutes.

### Consequences

* Good, because each opponent is measured at the time control E3 plays.
* Good, because the even opponent is even within its interval, [−31.7, +31.7].
* Neutral, because 2100 and 2150 play alike, +201.4 and +202.6, and 2100 is the nearer to +200.
* Bad, because the strength of Stockfish changes fast above 2500, so the stronger opponent is
  46.3 Elo past −200 while 2600 is 92.5 short of it.
* Bad, because the levels are measured against level 0 only; level 1.0 meets the same opponents
  without its own measurement, which is what E3 measures.

### Confirmation

The unit tests of `beast-arena` check that `e3.toml` plays these three levels, that every level
of E3 is one of those measured, and that both measuring experiments play level 0 under the
conditions of E3.

## Pros and Cons of the Options

### The levels nearest to +200, 0 and −200 Elo from level 0

* Good, because a weaker and a stronger opponent differ from the engine clearly beyond the
  intervals of 1000 games.
* Bad, because the score against the farther ones is nearer to 0 or 1, where the Elo is less
  precise.

### The levels nearest to +100, 0 and −100 Elo from level 0

* Good, because the scores stay nearer to 0.5, where the Elo is most precise.
* Bad, because the opponents differ less, so an effect of the opponent strength is harder to see.
