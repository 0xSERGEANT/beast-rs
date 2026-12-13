---
status: accepted
date: 2026-12-13
---

# Reference initiative weights

## Context and Problem Statement

Section 10 of the design doc makes `initiative_weight` a multiplier of the `InitiativeParams`
weights, with 0.0 turning the terms off, and ADR 0055 sets every initiative weight in the default
weights to 0, so that the classical engine stays as it is. A multiplier of weights that are 0 has
no effect. Where are the weights that `initiative_weight` scales?

## Decision Drivers

* The neutral profile gives the evaluation of the classical engine exactly.
* Every weight of `EvalParams` stays a `TaperedScore`, as section 8 says.
* A profile at `initiative_weight` 1.0 has terms worth playing for.

## Considered Options

* Reference weights in `beast-style`, which `eval_params` scales
* Non-zero weights in the default file with a multiplier in `EvalParams`

## Decision Outcome

Chosen option: "Reference weights in `beast-style`, which `eval_params` scales", because the
default weights then stay those of the classical engine, and `EvalParams` holds weights only.

* `crates/beast-style/params/initiative.toml` holds one `InitiativeParams`: the initiative weights
  at `initiative_weight` 1.0, in the format of ADR 0031. `beast-style` builds it into the crate
  and parses it once.
* `StyleProfile::eval_params(base)` returns `base` with `initiative` replaced by the reference
  weights times `initiative_weight`, the middlegame and endgame values of each weight each rounded
  to the nearest integer. At 0.0 every initiative weight is 0, which is the default.
* The reference weights are chosen by hand for now, like the hand-picked weights of ADR 0032, and
  a comment in the file says so; their calibration belongs to the experiments.

### Consequences

* Good, because `ClassicalEval::default()` and the neutral profile give the same evaluation.
* Good, because the reference weights are data that the experiments can change without code.
* Neutral, because the reference weights live in another crate than the other weights.

### Confirmation

A unit test checks that `eval_params` of the neutral profile returns the default weights
unchanged, and that a profile at `initiative_weight` 0.5 gives half of every reference weight; a
test parses the reference file and writes it back unchanged.

## Pros and Cons of the Options

### Reference weights in `beast-style`, which `eval_params` scales

* Good, because the default file stays the classical engine.
* Bad, because a reader finds the initiative weights in a second file.

### Non-zero weights in the default file with a multiplier in `EvalParams`

* Good, because every weight is in one file.
* Bad, because `EvalParams` would hold a number that is not a weight, against section 8.
