---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# SEE in `beast-core`

## Context and Problem Statement

Static exchange evaluation (SEE) is needed by several layers: quiescence search prunes moves by it,
`MovePicker` separates good captures from bad ones, `StylePolicy` changes the SEE threshold for
moves into the king zone, and `beast-arena` computes the sacrifice rate with it. Which layer should
SEE live in?

## Considered Options

* SEE in layer 2 as `Position::see_ge`
* SEE outside `beast-core`

## Decision Outcome

Chosen option: "SEE in layer 2 as `Position::see_ge`", because SEE requires x-ray attacks and
therefore bitboards, and it cannot be moved out of `beast-core` without breaking encapsulation.

### Consequences

* Good, because search, style, and `beast-arena` use the single `see_ge` implementation through the
  Position API.

### Confirmation

Unit tests of `see_ge` on hand-picked positions with a known exchange outcome.

## Pros and Cons of the Options

### SEE in layer 2 as `Position::see_ge`

* Good, because `beast-core` has access to the bitboards needed for x-ray attacks.

### SEE outside `beast-core`

* Bad, because SEE needs bitboards, and it cannot be moved out of `beast-core` without breaking
  encapsulation.
