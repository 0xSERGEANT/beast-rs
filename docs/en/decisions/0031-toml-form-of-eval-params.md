---
status: accepted
date: 2026-12-12
---

# TOML form of `EvalParams`

## Context and Problem Statement

The design doc states that every weight of `EvalParams` is a `TaperedScore` serialized to TOML,
and the style profiles of `beast-style` start from these weights. It does not say which library
reads and writes the TOML, how a `TaperedScore` looks in it, how strictly a file is read, or where
the default weights live. `TaperedScore` is a layer 0 type of `beast-core`, which has no
dependencies outside the standard library. How is `EvalParams` written in TOML?

## Decision Drivers

* `beast-core` keeps no dependencies outside the standard library.
* A mistyped or missing weight in a file is an error, not a silently ignored key or a silent
  default.
* The default weights have one source.

## Considered Options

* `serde` derives on the layer 0 types in `beast-core`, behind a feature
* `serde` only in `beast-eval`, with a `[mg, eg]` form for `TaperedScore`
* Default weights in Rust code
* Default weights in one TOML file that `EvalParams::default` reads

## Decision Outcome

Chosen options: "`serde` only in `beast-eval`, with a `[mg, eg]` form for `TaperedScore`" and
"Default weights in one TOML file that `EvalParams::default` reads", because `beast-core` stays
free of outside dependencies, and the file that holds the default weights is the same kind of file
that a style profile or a tuned set of weights is.

* `beast-eval` depends on `serde` with the `derive` feature and on `toml`. A `TaperedScore` is
  written as an array of two integers, `[mg, eg]`, through a conversion in `beast-eval`.
* Every parameter structure rejects unknown keys, and every field is required.
* The default weights are in `crates/beast-eval/params/default.toml`. `EvalParams::default()`
  parses that file, which `include_str!` builds into the crate; a unit test checks that it parses
  and that writing the parsed weights gives back the same weights.

### Consequences

* Good, because `beast-core` has no outside dependency.
* Good, because a typing mistake in a weight file fails when it is read.
* Neutral, because `EvalParams::default()` parses TOML each time it is called; the engine calls
  it once.
* Bad, because the conversion of `TaperedScore` is code of `beast-eval` that has to be tested on
  its own.

### Confirmation

The manifest of `beast-core` has no `serde`. Unit tests of
`beast-eval` read the default file, write it back, and reject a file with an unknown key and a
file with a missing one.

## Pros and Cons of the Options

### `serde` derives on the layer 0 types in `beast-core`, behind a feature

* Good, because `TaperedScore` serializes without extra code.
* Bad, because `beast-core` gains an outside dependency for one type.

### `serde` only in `beast-eval`, with a `[mg, eg]` form for `TaperedScore`

* Good, because the dependency stays in the crate that needs it.
* Bad, because the conversion is written by hand.

### Default weights in Rust code

* Good, because no parsing is needed at run time.
* Bad, because the default weights and the files of profiles are written in two different forms.

### Default weights in one TOML file that `EvalParams::default` reads

* Good, because the defaults are a file of the same form as every other set of weights.
* Bad, because a mistake in the file shows only when it is parsed, which a unit test does.
