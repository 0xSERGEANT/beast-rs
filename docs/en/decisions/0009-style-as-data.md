---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# Style as data: `StyleProfile` and `SearchPolicy`

## Context and Problem Statement

The playing style is set by an aggression coefficient from 0 to 1 that controls six evaluation and
search parameters: at level 0 the engine plays classically, and higher levels shift evaluation and
search toward initiative and attacks on the king. How should style be expressed in code so that the
experiments measure the effect of aggression itself?

## Decision Drivers

* The neutral profile must reproduce the classical engine's search with no differences whatsoever.
* All differences observed in the experiments must be caused by the profile itself.
* In ablation matches, style components are enabled one at a time.
* Neither evaluation nor search has any notion of what "aggression" is.

## Considered Options

* Style as data: the `StyleProfile` structure and the `SearchPolicy` trait
* Separate code branches

## Decision Outcome

Chosen option: "Style as data: the `StyleProfile` structure and the `SearchPolicy` trait", because
the neutral profile then reproduces the classical engine node for node, and all differences in the
experiments can be attributed to the profile.

### Consequences

* Good, because `beast-style` turns a profile into two outputs: a weight set for `ClassicalEval` and
  a `SearchPolicy` implementation.
* Good, because evaluation is style-neutral: the initiative terms are ordinary components with their
  own weights.
* Good, because the main matches use a single `at_level(...)` axis, and ablation matches enable
  components one at a time via `only(...)`.
* Neutral, because the search consults the policy at every point where it prunes or reduces
  branches and computes `MoveFacts` for it; the default `SearchPolicy` methods correspond to the
  classical engine, so `ClassicalPolicy` contains no code at all.

### Confirmation

Differential test: `StylePolicy` with the `NEUTRAL` profile, on a set of node-limited positions,
chooses the same move, reports the same score, and visits the same number of nodes as
`ClassicalPolicy`.

## Pros and Cons of the Options

### Style as data: the `StyleProfile` structure and the `SearchPolicy` trait

* Good, because the neutral profile reproduces the classical engine node for node.
* Good, because style components can be enabled one at a time for ablation.

### Separate code branches

* Bad, because there is no way to prove that the neutral profile reproduces the classical engine
  node for node, so differences in the experiments could not be attributed to the profile.
* Bad, because ablation of individual components via `only(...)` is impossible.
