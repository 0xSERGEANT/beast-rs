---
status: accepted
date: 2026-12-10
---

# Strict move notation and exhaustive parse errors

## Context and Problem Statement

`parse_san` reads more than Standard Algebraic Notation: it accepts `0-0` for castling, a promotion
without `=`, and a capture mark that does not match the board, as in `Rxd4` onto an empty square.
`parse_uci_move` rejects `0000`, the null move of UCI, and `e1h1`, castling written as the king
taking its rook, but no document says so. `FenError` and `MoveParseError` may also gain variants,
and nothing decides whether code outside `beast-core` has to handle them. Which forms do the
parsers accept, and how are their errors matched?

## Decision Drivers

* `parse_san` reads the PGN files of `beast-arena`, which `fastchess` and the engine itself write
  in the standard form.
* A move is never read differently from what its text says.
* Chess960 is out of scope.
* All crates of the workspace are built together; no crate is published for other users.

## Considered Options

* Strict SAN of the PGN standard
* Lenient SAN with the accepted forms documented
* `0000` and `e1h1` rejected by `parse_uci_move`
* `0000` read as a null move and `e1h1` as castling
* Exhaustive error enums
* Error enums with `#[non_exhaustive]`

## Decision Outcome

Chosen options: "Strict SAN of the PGN standard", "`0000` and `e1h1` rejected by `parse_uci_move`",
and "Exhaustive error enums", because a parser that accepts only the standard form cannot misread
a move, the null move and Chess960 castling are not moves of a position under the rules this
engine plays, and an exhaustive match makes the compiler point at every place a new error has to
be handled.

`parse_san` accepts:

* castling as `O-O` and `O-O-O`, with the letter O;
* a pawn move as the destination square, a pawn capture as the origin file, `x` and the
  destination, and a promotion with `=` and the piece letter;
* a piece move as the piece letter, an optional origin file, rank or square, an `x` exactly when
  the move captures, and the destination square;
* after the move, an optional `+` or `#` and an optional annotation `!`, `?`, `!!`, `??`, `!?` or
  `?!`, which are not checked against the position.

A string outside this grammar is a `MoveParseError::Syntax`; a string in it that names no legal
move, including a capture mark onto an empty square or a missing one before a capture, is
`MoveParseError::Illegal`; a string that names more than one legal move is
`MoveParseError::Ambiguous`.

`parse_uci_move` rejects `0000` with `MoveParseError::Syntax`: it is not a move of the position,
and if the UCI layer ever has to read it, the layer handles it before calling the parser. It
rejects `e1h1` with `MoveParseError::Illegal`, as any other king move onto its own rook.

### Consequences

* Good, because a move read from text is the move the text names, mark for mark.
* Good, because a new variant of `FenError` or `MoveParseError` breaks the build of every `match`
  that does not handle it.
* Neutral, because check and annotation marks are read but not checked: PGN writers disagree on
  them, and they do not change which move is meant.
* Bad, because PGN written by hand or by tools that bend the standard is rejected instead of read.

### Confirmation

Unit tests: one test per grammar rule with a string that breaks only that rule (`0-0`, `e8Q`,
`Rxd4` onto an empty square, `Rd4` that captures, `N12e3`, `6xc5`, `xe5`, `d4e5`, `Pxe5`), each
with its error; tests that `parse_uci_move` rejects `0000` and `e1h1` with their errors. Fuzz
targets check that neither parser panics on any input.

## Pros and Cons of the Options

### Strict SAN of the PGN standard

* Good, because the text and the move cannot disagree.
* Bad, because nonstandard PGN cannot be read.

### Lenient SAN

* Good, because more PGN files can be read.
* Bad, because a capture mark that contradicts the board is silently ignored.
* Bad, because each accepted variant has to be documented and tested.

### `0000` and `e1h1` rejected

* Good, because the parser returns moves of the position only, and Chess960 stays out of scope.

### `0000` as a null move and `e1h1` as castling

* Good, because GUIs that send them would be understood.
* Bad, because a null move is not a `Move` of the position, and `e1h1` is Chess960 notation.

### Exhaustive error enums

* Good, because the compiler finds every unhandled new error.
* Neutral, because adding a variant is a breaking change, which matters only for published crates.

### Error enums with `#[non_exhaustive]`

* Good, because variants can be added without breaking other crates.
* Bad, because every `match` outside `beast-core` needs a wildcard arm that hides new errors.
