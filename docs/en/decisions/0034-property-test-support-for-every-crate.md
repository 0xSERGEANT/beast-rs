---
status: accepted
date: 2026-12-12
---

# Property test support for every crate

## Context and Problem Statement

ADR 0026 fixes how the property tests of `beast-core` choose their seed: a fixed seed unless
`PROPTEST_RNG_SEED` names another, no regression files, and a CI job with a random seed. The
configuration lives in a module of `beast-core` that only its own tests see. The evaluation tests
of `beast-eval`, and later those of the search, also need property tests, and they need random
positions, which `beast-core` already builds from random games. How do the other crates get the
same configuration and positions?

## Decision Drivers

* Every property test of the workspace follows ADR 0026.
* One generator of random positions serves every crate.
* The engine itself does not depend on `proptest`.

## Considered Options

* A `test-support` feature of `beast-core`
* A copy of the configuration in each crate

## Decision Outcome

Chosen option: "A `test-support` feature of `beast-core`", because one configuration and one
generator then serve every crate, and only test builds turn the feature on.

* The `test-support` feature of `beast-core` makes `proptest` an optional dependency and exposes
  the module `beast_core::test_support` with the shared configuration and a strategy of random
  positions reached by random games from fixed start positions.
* Other crates enable the feature only in their `dev-dependencies` on `beast-core`.
* `cargo xtask proptest-random` runs the tests of the whole workspace with the new seed.
* ADR 0026 then applies to every crate of the workspace.

### Consequences

* Good, because a seed printed by the random job repeats a failure in any crate.
* Neutral, because `beast-core` gains a public module that exists only with the feature.
* Bad, because a change to the shared strategy changes the cases of every crate at once.

### Confirmation

The manifests show `proptest` as an optional dependency of `beast-core`
behind `test-support`, and only in `dev-dependencies` elsewhere. The unit tests of the
configuration move with it.

## Pros and Cons of the Options

### A `test-support` feature of `beast-core`

* Good, because there is one configuration and one generator.
* Bad, because the feature is part of the manifest of `beast-core`.

### A copy of the configuration in each crate

* Good, because no crate depends on test code of another.
* Bad, because the copies can drift apart, which ADR 0026 exists to prevent.
