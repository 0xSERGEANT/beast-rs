---
status: accepted
date: 2026-12-13
---

# Draws, the draw score and the quiescence search

## Context and Problem Statement

Section 9 of the design doc has the main search check repetition and the fifty-move rule, and
`SearchPolicy::draw_score(us)` give the score of a draw, where section 10 turns it into contempt:
`-contempt` for the engine's own side. The quiescence search considers captures and check
evasions and prunes moves by SEE. The design doc does not say at which nodes draws are detected,
which side `us` is, how the score of a draw reaches a node where the other side moves, or what
the quiescence search does in check, with the transposition table and with draws. How are draws
scored, and what does the quiescence search cover?

No other options were considered: `us` as the side to move at the root is the one reading under
which the contempt of section 10 works without the policy knowing the root, and the rules of the
quiescence search are the usual ones of classical engines.

## Decision Drivers

* A draw by the rules is never scored as anything but the draw score.
* The policy knows nothing about the tree: it gets facts, never the position.
* The quiescence search ends on every position.

## Considered Options

* The rules below

## Decision Outcome

Chosen option: "The rules below", because they make the draw of the design doc exact and keep the
quiescence search as section 9 describes it.

* At every node of the main search but the root, before the transposition table, the position is a
  draw when `is_repetition(ply)` holds (ADR 0016), when `has_insufficient_material` holds, or when
  the halfmove clock is at least 100, unless the side to move is in check and has no legal move:
  a mate on the hundredth half-move stands (FIDE Laws, article 9.3).
* The search calls `draw_score(us)` with `us` the side to move at the root. The policy returns the
  draw from the perspective of `us`, and the search negates it at the nodes where the other side
  moves.
* The quiescence search, out of check, first takes the static evaluation as a lower bound (stand
  pat) and returns it when it reaches beta. It then tries the moves of `generate::<Captures>` by
  MVV-LVA, skipping a move when `see_ge(mv, policy.qsearch_see_threshold(&facts))` does not
  hold.
* In check, the quiescence search tries every evasion without standing pat, and a position
  without an evasion is mate.
* The quiescence search uses neither the transposition table nor draw detection: a capture can
  never repeat a position, and the main search has already checked the position it starts from.

### Consequences

* Good, because `ClassicalPolicy` scores every draw zero, and a contempt changes the sign the way
  section 10 means.
* Neutral, because the quiescence search may miss a repetition reached through check evasions
  alone.

### Confirmation

Unit tests of `beast-search`: a repetition, insufficient material and the fifty-move rule score
the draw score; a mate on the hundredth half-move is a mate; a recording policy that returns a
non-zero draw score shows the search calls it with the root side and negates it for the other
side; the quiescence search stands pat out of check and finds a mate in check.
