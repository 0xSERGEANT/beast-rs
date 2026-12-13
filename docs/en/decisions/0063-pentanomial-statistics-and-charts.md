---
status: accepted
date: 2026-12-14
---

# Pentanomial statistics and charts

## Context and Problem Statement

ADR 0012 and section 12 of the design doc have `stats` compute Elo with a 95% confidence interval
under the pentanomial model and draw charts for the report. They do not say how the pairs of games
are found in the PGN of fastchess, what is done with a pair that is not complete, how the interval
is computed, which intervals the style metrics get, or how the charts are drawn. How does `stats`
compute its results and draw them?

## Decision Drivers

* A pair is the two games of one position with the colors swapped, as the pentanomial model needs.
* The computation is checked on synthetic results with a known answer.
* The charts add no dependency.

## Considered Options

* Charts as SVG written by `stats`
* Charts drawn by a plotting crate

## Decision Outcome

Chosen option: "Charts as SVG written by `stats`", because a few bar charts with error bars are a
small amount of SVG and need no new dependency.

* The two games of a pair share the `Round` tag of fastchess, and `games.csv` keeps it; a round
  with one game, as at the end of a stopped match, is left out.
* A pair scores 0, 0.5, 1, 1.5 or 2 for the configuration; the pentanomial counts are the numbers
  of pairs of each score. With `N` pairs, the pair scores `x` halved to [0, 1], their mean `μ` and
  their variance `σ² = Σ p · (x − μ)²`, the interval of the score is `μ ± 1.96 · σ / √N`, bounded
  to [0, 1], and the Elo of a score `s` is `−400 · log10(1 / s − 1)`, so a score of 0 or 1 is an
  Elo of minus or plus infinity, written `-inf` and `inf`.
* The sacrifice rate and the king pressure are ratios of sums over moves, so their 95% intervals
  are those of a ratio estimator with the games as clusters; the decisiveness and the game length
  are means over games, with the interval `mean ± 1.96 · s / √n`.
* `stats` writes `target/arena/<name>/stats.csv`, one row per match: the pentanomial counts, the
  score, the Elo and its interval, and every metric with its interval, and the charts `elo.svg`
  and one SVG per metric: a bar per match with its interval.

### Consequences

* Good, because the result of every match comes with its interval and the counts it rests on.
* Good, because the charts are text that opens in any browser and can be checked by a test.
* Bad, because the charts are plain, with no styling beyond axes, bars and labels.

### Confirmation

Tests on synthetic results check the pentanomial counts, a known Elo and interval, the infinite
cases, the left-out rounds, the intervals of the metrics, and the bars and labels of a chart.

## Pros and Cons of the Options

### Charts as SVG written by `stats`

* Good, because nothing new is built or downloaded.
* Bad, because every chart type is code of the arena.

### Charts drawn by a plotting crate

* Good, because richer charts come with little code.
* Bad, because a plotting crate and its dependencies would be built for a few bar charts.
