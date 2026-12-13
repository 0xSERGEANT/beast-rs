---
status: accepted
date: 2026-12-13
---

# Own king attack weights

## Context and Problem Statement

Section 10 of the design doc lets `king_attack_scale` scale the attack weights of `KingSafetyParams`
"without affecting the engine's own defense". The evaluation is symmetric: one weight set serves
both colors, and it does not know which side the engine plays. Scaled for both sides, a heavier
attack weight would also make the engine fear the attack on its own king more, which changes its
defense. How does the scale reach only the attack of the engine's side?

## Decision Drivers

* The attack of the engine's side changes; the weight of the attack on its own king does not.
* The `Evaluator` trait and the symmetric evaluation of the classical engine stay as they are.
* The neutral profile gives the evaluation of the classical engine exactly.

## Considered Options

* Own attack weights and the side they apply to
* One scale for the attack weights of both sides

## Decision Outcome

Chosen option: "Own attack weights and the side they apply to", because it is the only one of the
two that leaves the engine's defense alone.

* `KingSafetyParams` gains `own_attack`, a second set of the four attack weights, knight, bishop,
  rook and queen. In the default weights they are equal to the attack weights.
* `ClassicalEval` gains `set_own_side(Option<Color>)`. With `Some(side)`, the attack of `side` on
  the enemy king zone is weighed with `own_attack`, and the attack of the other side with the
  attack weights; with `None`, the default, both use the attack weights, so the evaluation is
  symmetric again.
* `StyleProfile::eval_params(base)` sets `own_attack` to the attack weights of `base` times
  `king_attack_scale`, each value rounded to the nearest integer; the attack weights and the pawn
  shield, the engine's defense, stay as they are.
* `Searcher` gains `eval_mut`, and the engine sets the side to move at the root as the own side
  before each search. The `Evaluator` trait does not change.
* The tables are not cleared when the own side changes; within a game the engine's side does not
  change.

### Consequences

* Good, because a higher scale makes the engine attack more without making it more afraid.
* Good, because with equal weights the evaluation of either own side is that of the classical
  engine.
* Bad, because the evaluation of a profile is no longer symmetric between the colors, so its
  symmetry tests use the default weights.

### Confirmation

A unit test with `own_attack` above the attack weights shows that only the trace of the own side
changes, and that the other side's attack term is the same as without an own side; the symmetry
tests run with the own side unset and with equal weights.

## Pros and Cons of the Options

### Own attack weights and the side they apply to

* Good, because the attack on the engine's own king keeps its weight.
* Bad, because the evaluation needs to know the engine's side.

### One scale for the attack weights of both sides

* Good, because the evaluation stays symmetric and needs nothing new.
* Bad, because the engine would also weigh the attack on its own king more, which the design doc
  rules out.
