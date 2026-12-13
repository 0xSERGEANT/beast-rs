---
status: accepted
date: 2026-12-13
---

# SPRT against the previous version

## Context and Problem Statement

ADR 0012 validates every search change that affects play by an SPRT match against the previous
version, with hypotheses [0, 5] Elo and α = β = 0.05, and section 12 of the design doc repeats
it. Neither says how the two versions are built, under which conditions they play, which Elo model
the hypotheses use, when a match without a decision ends, or where its result is kept. How does
`cargo xtask sprt <base-ref>` run and report the test?

## Decision Drivers

* A heuristic is accepted or rejected by one command, which leaves a result that the commit
  message can quote.
* The test plays under the conditions of the experiments: about 50 ms a move.
* The hypotheses mean what ADR 0012 says: 0 and 5 Elo.

## Considered Options

* Logistic Elo (`model=logistic`)
* Normalized Elo (`model=normalized`, the default of fastchess)

## Decision Outcome

Chosen option: "Logistic Elo (`model=logistic`)", because ADR 0012 states the hypotheses in plain
Elo, the unit of the rest of the study.

* `cargo xtask sprt <base-ref>` builds `beast-uci` in release twice: the base from a
  `git worktree` of `<base-ref>` in `target/sprt/`, which it removes afterwards, and the new version
  from the working copy, uncommitted changes included. A base without `beast-uci` is refused.
* It runs the fastchess of `FASTCHESS` (ADR 0047) with the two builds as `base` and `new`, at
  `tc=8+0.08`, under which the engine spends its default 50 ms a move (ADR 0044), from the
  positions of ADR 0049, each played with both colors, without adjudication, and with
  `-sprt elo0=0 elo1=5 alpha=0.05 beta=0.05 model=logistic`.
* The match ends when the log-likelihood ratio crosses a bound, or after 20 000 games; a match
  that reaches the cap without a decision counts as a failure.
* It plays `--concurrency N` games at a time, half the logical CPUs by default.
* Every game is judged by the replay of ADR 0047; a game that breaks the rules fails the command,
  whatever the ratio.
* It keeps the PGN and the final results block of fastchess in `target/sprt/`, in a file named
  after the two versions, and prints one line for the commit message: the bounds, the
  log-likelihood ratio, the Elo difference with its interval, and the number of games. It exits
  with 0 only when H1 is accepted.
* A heuristic whose test accepts H0 is not committed. Its parameters may be corrected once, with
  the reason in the commit message, before a second test.

### Consequences

* Good, because the commit of every heuristic carries the evidence for it.
* Good, because a heuristic that breaks a rule is caught even when it wins.
* Neutral, because games played on time do not repeat exactly; the bench fingerprint (ADR 0050)
  remains the exact check.
* Bad, because a test takes up to a few hours of machine time.

### Confirmation

Unit tests of the arguments of fastchess, the reading of its results block and the commit line;
a test of a heuristic by the user, whose result is in the commit of the heuristic.

## Pros and Cons of the Options

### Logistic Elo (`model=logistic`)

* Good, because 0 and 5 Elo mean the same as in ADR 0012 and in the reports of the study.
* Bad, because the number of games it needs depends more on the draw rate.

### Normalized Elo (`model=normalized`, the default of fastchess)

* Good, because it is the model of current testing frameworks and depends less on the draw rate.
* Bad, because 5 normalized Elo is not the 5 Elo of ADR 0012.
