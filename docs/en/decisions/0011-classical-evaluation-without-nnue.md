---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# Classical evaluation without NNUE

## Context and Problem Statement

The aggression profile changes evaluation weights, and the study measures how these changes affect
playing strength and style. Which evaluation function should the engine use?

## Decision Drivers

* The style must be defined by explicit, measurable parameters.

## Considered Options

* Classical tapered evaluation with explicit `EvalParams` weights
* NNUE and other neural network evaluations

## Decision Outcome

Chosen option: "Classical tapered evaluation with explicit `EvalParams` weights", because the style
must be defined by explicit, measurable parameters.

### Consequences

* Good, because all weights are `TaperedScore` values in the `EvalParams` structure, which is
  serialized to TOML, and the style profile scales individual weight groups.
* Neutral, because the weights can later be tuned via Texel tuning (nice to have).

### Confirmation

`ClassicalEval::evaluate_traced` returns the contribution of each term separately through
`EvalTrace`; unit tests of individual terms and per-term symmetry checks are built on it.

## Pros and Cons of the Options

### Classical tapered evaluation with explicit `EvalParams` weights

* Good, because every style parameter maps to explicit, measurable weights.

### NNUE and other neural network evaluations

* Bad, because the style would not be defined by explicit, measurable parameters.
