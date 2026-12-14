---
status: accepted
date: 2026-12-14
---

# Calibration of the MAX profile

## Context and Problem Statement

Section 10 of the design doc leaves the values of `MAX`, the end of the aggression axis, to short
matches, and ADR 0058 set it to a temporary 1.0, 2.0, 200, 2, true and 50 for `initiative_weight`,
`king_attack_scale`, `sacrifice_see_margin`, `king_threat_lmr_relief`, `king_threat_no_futility`
and `contempt`. The calibration moves that whole profile from `NEUTRAL` by a multiplier, plays each
multiple against level 0 and keeps the largest one whose Elo is not below −100. Which multiple of
the temporary `MAX` becomes `MAX`?

## Decision Drivers

* `MAX` ends the axis of E1 to E3: aggressive enough that its style shows, not so weak that its
  play falls apart.
* Each candidate plays one short match of 400 games against level 0, on the first 200 positions of
  `xtask/data/sprt.epd` at 50 ms per move, as in E1 to E3.
* The rule is fixed before the matches: the largest multiplier whose Elo, as estimated by its
  match, is not below −100.

## Considered Options

* The multiplier 0.5
* The multiplier 1
* The multiplier 1.5
* The multiplier 2

## Decision Outcome

Chosen option: "The multiplier 1", because it is the largest multiplier whose Elo is not below
−100: −80.4, while 1.5 gives −120.1 and 2 gives −128.0.

* `MAX` is 1.0, 2.0, 200, 2, true and 50, the values of ADR 0058, which are no longer temporary.
* The matches of `crates/beast-arena/experiments/max.toml` (ADR 0065), each a multiple of the
  temporary `MAX` against level 0, 200 pairs and none left out, gave:

| Multiplier | Profile | Pairs LL · LD · DD/WL · WD · WW | Score | Elo [95% interval] | Sacrifices / move | King pressure | Decisive | Plies |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0.5 | 0.5, 1.5, 100, 1, true, 25 | 44 · 36 · 89 · 19 · 12 | 0.399 | −71.3 [−99.7, −43.9] | 0.0132 | 0.821 | 0.803 | 140.5 |
| 1 | 1.0, 2.0, 200, 2, true, 50 | 57 · 29 · 76 · 24 · 14 | 0.386 | −80.4 [−112.0, −50.1] | 0.0169 | 0.885 | 0.843 | 136.2 |
| 1.5 | 1.5, 2.5, 300, 3, true, 75 | 66 · 42 · 63 · 17 · 12 | 0.334 | −120.1 [−153.4, −88.8] | 0.0173 | 0.937 | 0.833 | 129.6 |
| 2 | 2.0, 3.0, 400, 4, true, 100 | 73 · 27 · 79 · 10 · 11 | 0.324 | −128.0 [−161.3, −96.7] | 0.0188 | 0.999 | 0.893 | 123.8 |

* The metrics are those of the configuration, ADR 0062. The matches ran with
  `cargo xtask experiment crates/beast-arena/experiments/max.toml`, the engine of commit `c5edd3d`,
  fastchess 1.8.3, eight games at once on 16 logical CPUs, in 24 minutes.

### Consequences

* Good, because the end of the axis is measured rather than chosen by hand.
* Good, because the sacrifice rate, the king pressure and the game length move the same way with
  the multiplier, so `MAX` is a more aggressive style than its half.
* Neutral, because the interval of the multiplier 1, [−112.0, −50.1], reaches below −100: the rule
  uses the estimate, as fixed before the matches.
* Bad, because the multiplier does not tell which parameters cost the strength; E2 measures each
  alone.

### Confirmation

The unit tests of `beast-style` check `MAX` against these values, and those of `beast-arena` check
that `max.toml` holds the four multiples of them.

## Pros and Cons of the Options

### The multiplier 0.5

* Good, because it is the strongest of the four, −71.3 Elo.
* Bad, because its sacrifice rate and king pressure are the lowest, so the axis would end at a
  milder style while the multiplier 1 is still above −100.

### The multiplier 1

* Good, because it is the most aggressive multiple above −100 Elo.
* Neutral, because it is within 10 Elo of the multiplier 0.5, well inside both intervals.

### The multiplier 1.5

* Good, because its king pressure and sacrifice rate are higher still.
* Bad, because it loses 120.1 Elo, below −100.

### The multiplier 2

* Good, because it is the most aggressive of the four.
* Bad, because it loses 128.0 Elo, below −100.
