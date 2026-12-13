---
status: accepted
date: 2026-12-13
---

# Bench at a fixed depth

## Context and Problem Statement

ADR 0040 has the regression bench search each of its 12 positions for 50 000 nodes and print the
total node count as the fingerprint of the version. ADR 0035 checks the node limit before every
node, so a search with a node limit visits exactly that many nodes: the total is always 600 000,
whatever the search does, and fingerprints nothing. How does the bench limit its searches so that
the total changes when the search changes?

## Decision Drivers

* The fingerprint changes whenever a change to the search changes the tree it visits.
* The fingerprint is the same on every machine and in every build (ADR 0010).
* The bench takes a few seconds in a release build.

## Considered Options

* A fixed depth for every position
* The node limit, with the nodes of the last completed iteration as the fingerprint
* The node limit, with the best move, score and depth of each position as the fingerprint

## Decision Outcome

Chosen option: "A fixed depth for every position", because the number of nodes a search needs to
complete a depth is exactly what a change to the search changes, and it is the usual fingerprint
of engine benches.

* The bench searches each position to depth 6, with a transposition table of 16 MB, clearing the
  tables before each position. This replaces the 50 000 nodes of ADR 0040; the rest of ADR 0040
  stands.
* It prints, for each position, the nodes, the best move and the score, then
  `bench: <total> nodes`. The time goes to standard error, so standard output is the same on every
  run.

### Consequences

* Good, because the total moves with every change to ordering, pruning, the tables or the
  evaluation.
* Neutral, because the time of the bench now depends on the search: a change that grows the tree
  slows the bench, and the depth may need to change with the pruning to come.

### Confirmation

`cargo xtask bench` prints the same output twice in a row, and the same total as the bench in a
debug build.

## Pros and Cons of the Options

### A fixed depth for every position

* Good, because the total counts the work of the search.
* Bad, because the time of the bench is not fixed.

### The node limit, with the nodes of the last completed iteration as the fingerprint

* Good, because the time of the bench stays bounded.
* Bad, because the fingerprint ignores the unfinished iteration, where a change may show first,
  and is a number that nothing else in the engine reports.

### The node limit, with the best move, score and depth of each position as the fingerprint

* Good, because the fingerprint is what the engine plays.
* Bad, because many changes to the search leave the move, the score and the depth as they are, so
  the fingerprint misses them.
