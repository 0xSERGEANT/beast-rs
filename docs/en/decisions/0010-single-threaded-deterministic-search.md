---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# Single-threaded deterministic search

## Context and Problem Statement

Tests (the regression bench, UCI scenario tests, the style differential test) and the experiments
require the engine to behave identically for identical inputs. Should the search be multi-threaded?

## Decision Drivers

* Determinism required by tests and experiments.
* No randomness without a fixed seed.

## Considered Options

* Single-threaded search with node limits
* Multi-threaded search

## Decision Outcome

Chosen option: "Single-threaded search with node limits", because multi-threaded search breaks the
determinism required by tests and experiments.

### Consequences

* Good, because in node-limited mode with cleared search tables, the engine selects the same move
  and visits the same number of nodes for identical inputs.
* Neutral, because the `go` method starts the search on a background thread and returns a
  `SearchHandle`, while `stop` sets an `AtomicBool`; the search itself remains single-threaded.
* Neutral, because the experiments get parallelism by playing several matches at once (8 matches in
  parallel), not from a multi-threaded search.

### Confirmation

Regression bench: a fixed set of node-limited positions whose total node count serves as the
version's "fingerprint". UCI scenario tests: recorded node-limited sessions produce the expected
output.

## Pros and Cons of the Options

### Single-threaded search with node limits

* Good, because the search result is reproducible.

### Multi-threaded search

* Bad, because it breaks the determinism required by tests and experiments.
