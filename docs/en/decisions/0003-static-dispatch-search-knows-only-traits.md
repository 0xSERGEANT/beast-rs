---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# Static dispatch: search knows only traits

## Context and Problem Statement

Search has to work with any evaluation function and any style policy: the classical evaluation,
`StylePolicy`, and, in tests, custom implementations. Only `beast-engine` wires concrete
implementations together. How do we make search generic and guarantee that it accesses
`beast-eval` exclusively through the `Evaluator` trait?

## Decision Drivers

* Genericity must not add overhead to the search.
* Tests can substitute their own trait implementations.
* Search knows only the `Evaluator` trait, not a concrete evaluation.

## Considered Options

* Static dispatch: `Searcher<E: Evaluator, P: SearchPolicy>`
* Dynamic dispatch: `Box<dyn Evaluator>`, `Box<dyn SearchPolicy>`

## Decision Outcome

Chosen option: "Static dispatch: `Searcher<E: Evaluator, P: SearchPolicy>`", because
monomorphization eliminates the overhead, and tests can still substitute their own implementations.

### Consequences

* Good, because search tests use their own trait implementations: a material-only `Evaluator` and a
  `SearchPolicy` that records calls to verify that the policy is consulted at the right points.
* Good, because `ClassicalEval` in `beast-eval` is available only when the `classical` feature is
  enabled (it is on by default), and `beast-search` depends on `beast-eval` with
  `default-features = false`, so the search code has no access to a concrete evaluation.

### Confirmation

CI runs `cargo check -p beast-search`. If the search code ever references `ClassicalEval`, this
check fails.

## Pros and Cons of the Options

### Static dispatch: `Searcher<E: Evaluator, P: SearchPolicy>`

* Good, because monomorphization eliminates the overhead.
* Good, because tests can substitute their own implementations.

### Dynamic dispatch: `Box<dyn Evaluator>`, `Box<dyn SearchPolicy>`

* Bad, because it adds the overhead that static dispatch eliminates through monomorphization.
