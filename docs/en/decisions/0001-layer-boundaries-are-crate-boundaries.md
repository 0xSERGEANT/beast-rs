---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# Layer boundaries coincide with crate boundaries

## Context and Problem Statement

The key boundary in the system is the Position API: code above it never deals with the `Bitboard`
type, raw `u64` values, or attack tables. How do we guarantee that this boundary holds and that
dependencies between layers point one way?

No other options were considered: the requirement to hide bitboards from the upper layers led
directly to splitting them into crates.

## Decision Drivers

* The boundary must be enforced by the compiler, not by developer discipline.
* Each layer accesses only the public interface of the layers below it.
* Cyclic dependencies between layers must be impossible.

## Considered Options

* Layer boundaries coincide with crate boundaries

## Decision Outcome

Chosen option: "Layer boundaries coincide with crate boundaries", because Rust's visibility rules
and the split into crates then enforce the boundary, so it does not depend on developer discipline.

### Consequences

* Good, because the bitboards in `beast-core` have `pub(crate)` visibility, and other crates simply
  cannot import them.
* Good, because cyclic dependencies between crates are impossible: Cargo does not allow them.
* Neutral, because layers 0–2 are combined in the single `beast-core` crate, so inside it only
  `pub(crate)` visibility separates the bitboards from the Position API.

### Confirmation

CI runs `cargo xtask arch`, which reads `cargo metadata` and compares the actual dependency graph
between crates with the allowed one. Any dependency that bypasses the layering fails the build.
