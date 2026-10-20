---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# Magic bitboards instead of PEXT

## Context and Problem Statement

Bishop and rook attacks depend on the pieces on their lines and must be generated fast. Which attack
implementation should be the primary one?

## Decision Drivers

* Equal speed on any x86-64 or ARM processor.

## Considered Options

* Magic bitboards
* PEXT

## Decision Outcome

Chosen option: "Magic bitboards", because they are equally fast on any x86-64 or ARM processor,
whereas the PEXT instruction is very slow on AMD Zen 1/2.

### Consequences

* Neutral, because PEXT can be added later as an alternative behind a feature flag, at which point
  the two independent implementations will make a convenient pair for differential testing.

### Confirmation

Differential test: magic attacks match the reference ray-walking generator (`attacks::reference`)
on random placements (proptest).

## Pros and Cons of the Options

### Magic bitboards

* Good, because they are equally fast on any x86-64 or ARM processor.

### PEXT

* Bad, because the PEXT instruction is very slow on AMD Zen 1/2.
