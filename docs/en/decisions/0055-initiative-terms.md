---
status: accepted
date: 2026-12-13
---

# Initiative terms

## Context and Problem Statement

Section 8 of the design doc lists the initiative terms of the evaluation by name only: development
lead, open lines toward the enemy king, pawn storm, and the number of attacking pieces. It says that
they are ordinary terms with their own weights, which a style profile turns on, but not how each
is computed, how its weights are shaped, or what they are by default. What does each initiative
term count?

No other options were considered: each definition below is the plainest count of what its name
says, in the terms of the Position API, as the definitions of ADR 0033 are.

## Decision Drivers

* The classical engine plays as before: every initiative weight is 0 by default.
* Each term is computed and tested on its own, through `EvalTrace`, like the other terms.
* A term reads like a chess rule, through the Position API and `SquareSet` only.

## Considered Options

* The definitions below

## Decision Outcome

Chosen option: "The definitions below", because each is what its name in section 8 means, and
each can be checked on chosen positions.

* Every term is counted for each side, and the score takes the terms of White minus those of
  Black, as ADR 0033 says, so a lead of one side over the other is the difference of the two
  counts.
* **Development**: the knights and bishops of the side that are not on a start square of their
  kind (b1 and g1 for White knights, c1 and f1 for White bishops, the same squares on rank 8 for
  Black); one weight per such piece.
* **Open lines**: the file of the enemy king and the files next to it on which the side has no
  pawn; one weight per such file.
* **Pawn storm**: the pawns of the side on those same files, on ranks 4, 5 or 6 counted from the
  side's own edge; one weight per such pawn.
* **Attackers**: the knights, bishops, rooks and queens of the side that attack at least one square
  of the enemy king zone of ADR 0030; one weight for each count, 0, 1, 2, 3, and 4 or more.
* `EvalParams` gains `initiative: InitiativeParams` with the fields `development`, `open_lines`,
  `pawn_storm`, each one `TaperedScore`, and `attackers`, five of them. Every weight in
  `crates/beast-eval/params/default.toml` is `[0, 0]`.
* `Term` gains `Development`, `OpenLines`, `PawnStorm` and `Attackers`, so `EvalTrace` reports each
  of them for each color.

### Consequences

* Good, because the classical engine, its bench fingerprint included, does not change.
* Good, because each term is visible on its own in the trace.
* Neutral, because the terms cost time at every evaluation even while their weights are 0.

### Confirmation

Each term has unit tests on chosen positions that check its count for each color, and the
symmetry tests of the evaluation check it under the color flip and the mirror; the bench
fingerprint stays the same.
