---
status: accepted
date: 2026-12-14
---

# Styled charts and an HTML report

## Context and Problem Statement

ADR 0063 has `stats` draw a plain bar chart per result: a bar per match, labeled with the name of
the match, with axes, bars and labels and nothing more, and leaves the results of an experiment
spread over `stats.csv` and five separate files. Read for a report, such charts do not say what
was played, do not group the matches of one opponent, name every configuration twice, show the
same color for a gain and a loss of strength, and have a dark theme only where the system asks for
one. How do the results of an experiment look, and where are they read together?

## Decision Drivers

* Each chart reads on its own: what it measures, against whom, over how many games.
* The light and the dark theme are both designed, not one derived from the other, and the reader
  can choose.
* The results of an experiment are read in one place, without a server, a network or a new
  dependency.

## Considered Options

* Restyled SVG charts and a self-contained `report.html`
* Restyled SVG charts only

## Decision Outcome

Chosen option: "Restyled SVG charts and a self-contained `report.html`", because it keeps every
chart a file of its own and adds one page where the whole experiment is read, in either theme.

* Every chart has a title and a subtitle: the interval, the games per match and, when the
  experiment has one opponent, its name. With more than one opponent the rows are grouped by
  opponent, each group under a heading; a row is labeled with the configuration alone.
* A bar runs from zero, a solid baseline, with a rounded end and its 95% interval as a whisker;
  the rows are banded, the grid is faint, and a column at the right gives the value and, muted,
  its interval. An Elo bar is blue above zero and orange below, slots 1 and 2 of the reference
  palette of the charts; the metrics are blue. The two colors pass the color vision checks in both
  themes; the orange is below 3:1 against the light surface, so every bar carries its value and
  the report a table.
* Every color is a variable of one of two themes: light, on white, and dark, on `#191919`, with
  lighter blues and darker grids rather than inverted colors. A standalone SVG follows the
  `prefers-color-scheme` of the reader; each bar has a tooltip with its value and interval.
* `stats` also writes `target/arena/<name>/report.html`, one file with no external resource: a
  header with the experiment, its research questions and its plan (matches, games, positions,
  time per move and margin, seed, concurrency), a section for the strength with the Elo chart and
  how to read it, a section for the style with the four metric charts side by side, and a table
  of every match: the games won, drawn and lost, the pentanomial counts, the score, the Elo and
  every metric with its interval. The charts are inline, so they take their colors from the page;
  a switch of three buttons, Auto, Light and Dark, sets the theme and is remembered by the browser,
  a tooltip follows the pointer over a bar, and the page prints in the light theme.

### Consequences

* Good, because a chart, the table or the whole report can go into the report of the experiments
  as it is.
* Good, because the reader picks the theme, and either one is designed.
* Neutral, because `stats.csv` stays as ADR 0063 defines it; the games won, drawn and lost are in
  the report only.
* Bad, because the page has a short script, for the switch and the tooltips, that is code of the
  arena outside Rust.

### Confirmation

Unit tests check the grouping, the labels, the colors by sign, the value column, the variables of
both themes and the standalone theme of a chart, and the header, the sections, the table, the
switch and the absence of any external resource in the report; the report of a short real match
is rendered in a browser in both themes.

## Pros and Cons of the Options

### Restyled SVG charts and a self-contained `report.html`

* Good, because the whole experiment is read on one page, with a choice of theme.
* Bad, because the arena writes HTML, CSS and a script besides SVG.

### Restyled SVG charts only

* Good, because the arena writes SVG alone.
* Bad, because the results stay in six files, and the theme stays that of the system.
