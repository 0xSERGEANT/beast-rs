---
status: accepted
date: 2026-12-14
---

# Style metrics and their CSV

## Context and Problem Statement

Section 12 of the design doc defines four style metrics: the sacrifice rate, the king pressure,
the decisiveness and the game length, and has `metrics` replay the PGN through `Position` and save
them to CSV. It does not say whose moves count, which pieces the king pressure counts, from which
position the plies are counted, what happens to a game that cannot be replayed, or what the CSV
holds. How is each metric counted, and how is it written?

## Decision Drivers

* A metric is computed from a PGN alone, by the rules of the engine, so a test can check it on a
  hand-picked game.
* The king pressure measures what the evaluation of the style rewards.
* A game that does not replay stops the stage rather than being counted wrong.

## Considered Options

* King pressure counted for knights, bishops, rooks and queens
* King pressure counted for every piece, pawns and the king included

## Decision Outcome

Chosen option: "King pressure counted for knights, bishops, rooks and queens", because it is the
count of the attackers term of ADR 0055, so the metric measures what the profile rewards.

* `metrics` replays every game of every match from the FEN of its tag through `Position`, the moves
  read with `Position::parse_san` (ADR 0020). A move that does not parse or is not legal is an error
  that names the PGN and the game; a game without a result, `*`, is left out and counted.
* The moves that count are those of the configuration, the side named by the configuration in the
  `White` or `Black` tag, from the first move after the FEN to the end of the game.
* **Sacrifice rate**: the share of those moves for which `see_ge(mv, -100)` is false, before the
  move is made. Castling, en passant and promotions are never sacrifices, since `see_ge` answers
  them by the threshold alone (ADR 0022).
* **King pressure**: after each of those moves, the number of knights, bishops, rooks and queens of
  the configuration that attack at least one square of `king_zone` of the opponent, averaged over
  the moves.
* **Decisiveness**: the share of games won or lost, from the `Result` tag.
* **Game length**: the average number of plies played after the FEN.
* `target/arena/<name>/games.csv` has one row per game: `match`, `configuration`, `opponent`,
  `round`, `color` of the configuration, `score` of the configuration (1, 0.5 or 0), `plies`,
  `moves` of the configuration, `sacrifices` and `attackers`, the sum of the king pressure counts.
  `metrics.csv` has one row per match: `match`, `configuration`, `opponent`, `games`, `left_out`,
  and the four metrics.

### Consequences

* Good, because each metric is a count that a hand-picked game decides.
* Good, because `stats` computes its intervals from `games.csv` without reading the PGN again.
* Neutral, because the opponent's moves are not measured.

### Confirmation

Each metric has tests on hand-picked PGN games whose counts are worked out by hand; a game with an
illegal move is refused, and a game without a result is left out.

## Pros and Cons of the Options

### King pressure counted for knights, bishops, rooks and queens

* Good, because the metric and the attackers term count the same pieces.
* Bad, because a pawn storm that reaches the king zone does not count.

### King pressure counted for every piece, pawns and the king included

* Good, because every attacker counts.
* Bad, because pawns in front of their own king would count as pressure on the enemy king zone when
  the kings face each other in an ending.
