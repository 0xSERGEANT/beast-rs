---
status: accepted
date: 2026-10-10
decision-makers: 0xSERGEANT
---

# Experiment methodology: no opening book, pentanomial Elo, SPRT for regressions

## Context and Problem Statement

The main deliverable of the project is a reproducible experiment with statistically sound
conclusions about how aggression affects playing strength and style. The same matches are needed
during development to catch strength regressions. Which positions should matches start from, how
should Elo be computed, and how should changes that affect play be validated?

No other options were considered for the pentanomial model and SPRT.

## Decision Drivers

* Results must reflect the effect of aggression, not the peculiarities of a few openings.
* The Elo difference is measured with a 95% confidence interval.
* The regression test uses the same statistical machinery as the study.

## Considered Options

* Matches from a set of balanced starting positions without an opening book
* Matches with an opening book

## Decision Outcome

Chosen option: "Matches from a set of balanced starting positions without an opening book",
because with a book the results would reflect the peculiarities of a few openings rather than the
effect of aggression.

### Consequences

* Good, because each starting position is played twice, with the engines swapping colors, and
  `beast-arena stats` computes Elo with a 95% confidence interval using the pentanomial model.
* Good, because throughout development every search change that affects play is validated by an
  SPRT match against the previous version with hypotheses [0, 5] Elo (H0: the change does not
  improve play, H1: it improves play by at least 5 Elo; the size matches the typical gain from a
  single heuristic) and error probabilities α = β = 0.05.
* Neutral, because refactorings without functional changes are verified more cheaply, by matching
  the bench fingerprint.
* Neutral, because a custom opening book, if implemented, will be used only for demonstrations.

## Pros and Cons of the Options

### Matches from a set of balanced starting positions without an opening book

* Good, because the results reflect the effect of aggression, not the peculiarities of openings.

### Matches with an opening book

* Bad, because the results would reflect the peculiarities of a few openings rather than the effect
  of aggression.
