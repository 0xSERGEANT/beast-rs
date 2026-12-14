---
status: accepted
date: 2026-12-14
---

# Explicit profiles in experiments

## Context and Problem Statement

Section 10 of the design doc leaves the values of `MAX` to short matches, and the temporary `MAX`
of ADR 0058 is to be calibrated by moving the whole profile from `NEUTRAL` by the multipliers 0.5,
1, 1.5 and 2, each played against level 0. A configuration of ADR 0061 has only `level`, or `only`
and `level`, and a level is bounded to [0, 1], so the profiles beyond the temporary `MAX` cannot be
written in an experiment. How does an experiment give a configuration a profile of its own values?

## Decision Drivers

* The calibration matches run through the same stages as E1 to E3, with the same positions, time
  control and statistics.
* An experiment file records everything a run needs, so the profile it plays can be read in it.
* A profile in an experiment is checked as strictly as a `StyleFile` (ADR 0058).

## Considered Options

* A profile table in the configuration
* A path to a profile file in the configuration

## Decision Outcome

Chosen option: "A profile table in the configuration", because the experiment file then holds the
values it plays and is reproduced from that one file.

* A `[[configuration]]` has a `name` and either `level`, with `only` or without it, as in ADR 0061,
  or a table `profile` of the six keys of a profile, as a `StyleFile` holds them. Exactly one of
  `level` and `profile` is required, and `only` goes only with `level`.
* The table is read by `StyleProfile::from_toml`, so a missing or unknown key, a number that is not
  finite and a negative value where only non-negative ones make sense are refused, with the name of
  the configuration.
* `plan` writes the profile to `profiles/<name>.toml` as for every other configuration, and `run`
  passes it as `option.StyleFile`; nothing after `plan` changes.
* Opponents keep `level` and `stockfish_elo`.

### Consequences

* Good, because a calibration match is an ordinary experiment with a report.
* Good, because a profile in an experiment and a `StyleFile` are checked by the same code.
* Bad, because a configuration with a profile table does not say which level of the axis it is
  near; its name has to.

### Confirmation

Unit tests read a configuration with a profile table, refuse one with both `level` and `profile`,
with neither, with `only` beside `profile`, and with a profile key missing, unknown or negative,
and check that `plan` writes the table as the profile of the configuration.

## Pros and Cons of the Options

### A profile table in the configuration

* Good, because one file holds the experiment and its profiles.
* Bad, because a profile used by several experiments is written in each of them.

### A path to a profile file in the configuration

* Good, because a profile used by several experiments is written once.
* Bad, because an experiment depends on files beside it, which can change without it.
