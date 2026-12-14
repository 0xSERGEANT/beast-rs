---
status: accepted
date: 2026-12-14
---

# Quarter-scale runs of E1 to E3

## Context and Problem Statement

Section 12 of the design doc plans E1 with 2000 games per configuration and E2 and E3 with 1000,
about 20 000 games, which at 50 ms per move with eight games at once take about five hours. The
results are due in less than three hours from the end of the calibration (ADR 0066, ADR 0067).
Which runs answer the research questions in that time?

## Decision Drivers

* The results answer RQ1 to RQ3 with 95% intervals by the methods of ADR 0063.
* The runs finish with time left to write and check the results.
* The full plan stays as written and is reproduced by one command per experiment.

## Considered Options

* E1 to E3 at a quarter of their games
* E1 to E3 at half of their games
* No runs before the results are due

## Decision Outcome

Chosen option: "E1 to E3 at a quarter of their games", because its 5000 games take about 70
minutes, which leaves time for the results.

* `crates/beast-arena/experiments/e1-quick.toml`, `e2-quick.toml` and `e3-quick.toml` are
  `e1.toml`, `e2.toml` and `e3.toml` with `games` of 500, 250 and 250 and the names `e1-quick`,
  `e2-quick` and `e3-quick`; every configuration, opponent, position file, seed and time control
  is the same, and the positions are the first 250, 125 and 125.
* `e1.toml`, `e2.toml` and `e3.toml` keep the games of section 12, and the results say that they
  come from the quarter-scale runs.

### Consequences

* Good, because every research question gets an answer from the planned configurations and
  opponents.
* Bad, because the intervals are about twice as wide as those of the full runs, so smaller
  effects stay unresolved.
* Neutral, because the full runs reproduce with `cargo xtask experiment` on the full files.

### Confirmation

The unit tests of `beast-arena` check that each quarter-scale file is its full file with a quarter
of the games and its own name.

## Pros and Cons of the Options

### E1 to E3 at a quarter of their games

* Good, because it ends in about 70 minutes.
* Bad, because E2 and E3 have 125 pairs per match.

### E1 to E3 at half of their games

* Good, because the intervals are about 30% narrower than at a quarter.
* Bad, because its 10 000 games take about two and a half hours, leaving almost no time for the
  results.

### No runs before the results are due

* Good, because nothing is rushed.
* Bad, because the research questions stay unanswered.
