---
status: accepted
date: 2026-12-13
---

# Self-play match with fastchess

## Context and Problem Statement

Section 2 of the design doc completes the MVP when the engine plays games under a UCI GUI with no
rule violations or critical failures, verified by a series of matches with `fastchess`. The path
to fastchess comes from an environment variable. The design doc does not fix the version, the
games, or how a match is judged. Fastchess does not document the termination strings of its PGN
output. ADR 0040 keeps `xtask` free of dependencies on the engine crates. How does
`cargo xtask match` run and judge the series?

## Decision Drivers

* The judgement uses rules that the engine does not implement itself.
* The match runs in a few minutes on one machine and in CI.
* The result does not depend on fastchess strings that may change between versions.

## Considered Options

* Replay the PGN with `shakmaty` in `xtask`
* Replay the PGN with `beast-core` in `xtask`
* Read the termination strings of fastchess

## Decision Outcome

Chosen option: "Replay the PGN with `shakmaty` in `xtask`", because an independent library is a
true oracle for the legality of every move and the end of every game, and `xtask` still depends on
no engine crate.

* `cargo xtask match` builds `beast-uci` in release and runs the executable that `FASTCHESS`
  names; without the variable it fails and says how to set it. The version is fastchess
  v1.8.3-alpha, and CI builds it from that tag.
* The engine plays itself from the ten balanced positions of `xtask/data/openings.epd`, each with
  both colors (`-repeat`), 20 games in all, at `tc=8+0.08`, two at a time, without adjudication,
  writing the PGN under `target/match/`.
* The match passes when fastchess exits with 0, when every game of the PGN replays move by move
  with `shakmaty` 0.30.3 from its opening, and when each game ends in a position that ends the game
  under the FIDE Laws (checkmate, stalemate, threefold repetition, the fifty-move rule or
  insufficient material) with the result that position gives.
* CI runs `cargo xtask match` as a job of its own.

### Consequences

* Good, because an illegal move, a loss on time, a crash or a stalled engine leaves a game that
  does not end by the rules, which the replay rejects whatever fastchess calls it.
* Neutral, because `xtask` depends on `shakmaty`, as `beast-core` does for its differential tests.
* Bad, because the match costs a few minutes in CI and the build of fastchess.

### Confirmation

`cargo xtask match` passes on the finished engine; a PGN with an illegal move, or a game cut off
before its end, makes the check fail in unit tests of the replay.

## Pros and Cons of the Options

### Replay the PGN with `shakmaty` in `xtask`

* Good, because the oracle is independent of the engine.
* Bad, because `xtask` gains a dependency.

### Replay the PGN with `beast-core` in `xtask`

* Good, because the rules are the ones the engine plays by.
* Bad, because an error in `beast-core` would hide in both the games and their judge, and `xtask`
  would depend on the crates it checks (ADR 0040).

### Read the termination strings of fastchess

* Good, because it needs no replay.
* Bad, because the strings are not documented and may change with a version.
