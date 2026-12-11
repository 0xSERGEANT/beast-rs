---
status: accepted
date: 2026-12-10
---

# Repetition: once in the search tree, twice before the root

## Context and Problem Statement

Under FIDE rules a game is drawn after a threefold repetition. The search asks
`is_repetition(plies_from_root)` in every node, and the answer decides whether the node is scored as
a draw. Positions before the root are the real history of the game; positions after the root are
only lines the search explores. How many repetitions make a position a draw?

## Considered Options

* One repetition in the tree, two before the root
* Always one repetition
* Always two repetitions (the FIDE threefold repetition)

## Decision Outcome

Chosen option: "One repetition in the tree, two before the root", because a side that can repeat a
position in the tree can also repeat it a third time, so the first repetition is already a draw,
while repetitions from the game history before the root are not a draw until there are two of them.

### Consequences

* Good, because the search does not spend nodes on lines that reduce to a repetition.
* Good, because repetitions from the game history are not scored as a draw too early.
* Neutral, because the position is looked for among earlier positions with the same side to move,
  no further back than `halfmove_clock` and no further than the last null move; a repetition of the
  root position counts as a repetition before the root.

### Confirmation

Unit tests: a repetition in the tree is detected the first time, a repetition before the root only
the second time; a position repeated across a null move is not a repetition. A property test over
random games compares `is_repetition` with a slow version that looks through the whole history
back to the last null move, without the `halfmove_clock` bound, and the answers must be equal: the
bound is only an optimization, because no position before a capture or a pawn move can occur again
after it.

This section was corrected on 2026-12-10; the decision did not change. The earlier text promised a
test that a capture or pawn move stops the search for repetitions, and such a test cannot fail for
the reason above.

## Pros and Cons of the Options

### One repetition in the tree, two before the root

* Good, because it fits both the rules and the needs of the search.

### Always one repetition

* Good, because it is simpler.
* Bad, because a position that occurred in the game only twice is scored as a draw.

### Always two repetitions

* Good, because it matches the FIDE rules literally.
* Bad, because the search does not notice a draw by repetition until a line repeats the position
  twice.
