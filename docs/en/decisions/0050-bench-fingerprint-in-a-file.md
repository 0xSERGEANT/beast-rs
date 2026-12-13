---
status: accepted
date: 2026-12-13
---

# Bench fingerprint in a file

## Context and Problem Statement

Section 12 of the design doc verifies a refactoring without functional changes by the bench
fingerprint (ADR 0040, ADR 0042), and every heuristic changes it. The fingerprint is printed by
`cargo xtask bench` but kept nowhere, so a change of it goes unnoticed unless someone compares by
hand. Where is the expected fingerprint kept, and who compares it?

## Decision Drivers

* A change that alters the search by accident fails a check.
* A change that alters it on purpose shows the new fingerprint in its diff.

## Considered Options

* Keep the fingerprint in a file that `cargo xtask bench` compares
* Write the fingerprint only in commit messages

## Decision Outcome

Chosen option: "Keep the fingerprint in a file that `cargo xtask bench` compares", because CI then
catches an unintended change and the diff shows an intended one.

* `crates/beast-search/bench.txt` holds the expected node total, one number.
* `cargo xtask bench` runs the bench, reads its `bench: <total> nodes` line and fails when the
  total differs, naming both numbers and the file to update when the change is meant to alter play.
* A commit that changes play updates the file and names the new total in its message as
  `Bench: <total>`.

### Consequences

* Good, because a refactoring is checked by the CI job that already runs the bench.
* Neutral, because every change that alters play edits one more file.

### Confirmation

Unit tests of the reading of the bench line and of the comparison; the CI job `bench` fails on a
changed search until the file is updated.

## Pros and Cons of the Options

### Keep the fingerprint in a file that `cargo xtask bench` compares

* Good, because the check is automatic.
* Bad, because the file must be updated with every change of play.

### Write the fingerprint only in commit messages

* Good, because no file changes.
* Bad, because nothing compares the numbers, so an unintended change passes.
