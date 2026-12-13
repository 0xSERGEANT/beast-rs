---
status: accepted
date: 2026-12-13
---

# Style profile format and levels

## Context and Problem Statement

Section 10 of the design doc gives `StyleProfile` six parameters, serde, the constants `NEUTRAL`
and `MAX`, `at_level`, which moves numbers linearly and turns booleans on from level 0.5, and
`only` for ablation. It leaves open the file format, the values of `MAX`, how integers are rounded
and levels bounded, and what `only` keeps of the rest. ADR 0031 also allows `serde` and `toml` in
`beast-eval` only. How is a profile written, and what do its constructors return?

No other options were considered: the format is the one ADR 0031 chose for weights, and the rest
follows the words of section 10 wherever they settle a question.

## Decision Drivers

* A profile file is checked as strictly as a weights file.
* `at_level(0.0)` and every `only(_, 0.0)` are `NEUTRAL`.
* The values of `MAX` are marked as temporary until the experiments calibrate them.

## Considered Options

* The rules below

## Decision Outcome

Chosen option: "The rules below", because they extend the rules of ADR 0031 to profiles.

* `beast-style` depends on `serde` and `toml`, as `beast-eval` does. A profile is a TOML table with
  the six keys of section 10; an unknown or missing key is an error, and so is a value that is not
  finite, or a negative `initiative_weight`, `king_attack_scale`, `sacrifice_see_margin` or
  `king_threat_lmr_relief`. `StyleProfile::from_toml` and `to_toml` read and write it.
* `NEUTRAL` is `initiative_weight` 0.0, `king_attack_scale` 1.0, `sacrifice_see_margin` 0,
  `king_threat_lmr_relief` 0, `king_threat_no_futility` false, `contempt` 0.
* `MAX` is, for now, 1.0, 2.0, 200, 2, true and 50 in the same order, with a comment in the code
  that these values are temporary until the experiments calibrate them.
* `at_level(level)` bounds the level to [0, 1]. Each number is
  `NEUTRAL + (MAX − NEUTRAL) · level`, integers rounded to the nearest, halves away from zero; each
  boolean is that of `MAX` from level 0.5 and that of `NEUTRAL` below it.
* `only(component, level)` is `NEUTRAL` with the one parameter that `component` names taken from
  `at_level(level)`. `Component` names the six parameters.

### Consequences

* Good, because a profile in a file is checked like the default weights.
* Good, because the main axis and the ablation axis meet at `NEUTRAL`.
* Neutral, because `MAX` changes when the experiments calibrate it.

### Confirmation

Unit tests check the round trip of `NEUTRAL` and `MAX` through TOML, the refusal of an unknown key,
a missing key and each invalid value, `at_level` at 0, 0.25, 0.5 and 1, rounding and bounding
included, and `only` for every component.
