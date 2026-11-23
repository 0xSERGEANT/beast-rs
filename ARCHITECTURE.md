# Architecture

The file describes what the repository contains now; the target design is in
[docs/en/design.md](docs/en/design.md). Engine crates are added to the table below as
they are created.

## Crates and allowed dependencies

`cargo xtask arch` reads this table and compares it with the workspace crates reported by
`cargo metadata`: their dependencies on each other (normal, build, and dev) and their type (`lib`,
`bin`, or `lib + bin`). The check fails in both directions: a crate or dependency that exists but
is not listed, a crate or dependency that is listed but does not exist, and a type that differs.

| Crate | Allowed dependencies | Type |
| --- | --- | --- |
| `beast-core` | — | lib |
| `xtask` | — | bin |

## Layer 0: domain types

`crates/beast-core/src/types/` (`beast_core::types`) holds chess concepts as newtypes and enums;
nothing in it knows how the board is stored. One file per concept: `color.rs`, `piece.rs`,
`square.rs` (`Square`, `File`, `Rank`), `square_set.rs`, `moves.rs` (`Move`, `MoveKind`,
`MoveList`), `castling.rs` (`CastlingRights`, `Side`), `score.rs`, `tapered.rs` (`Phase`,
`TaperedScore`), `depth.rs` (`Depth`, `Ply`).

Tests live next to the code, in a `#[cfg(test)] mod tests` at the end of each file. Property tests
use proptest with the fixed seed from `proptest.rs`, so every run checks the same cases.
That `Depth` and `Ply` do not mix is a `compile_fail` doctest on `Depth`.

Invariants:

- An invalid value cannot be constructed. Constructors from raw numbers return `Option`
  (`Square::from_index`, `File::from_index`, `Rank::from_index`, `Phase::new`, `Ply::new`), and
  `Move::new_promotion` rejects pawns and kings. `Score::cp` clamps to the centipawn range, so a
  centipawn score never reads as a mate.
- `SquareSet` keeps its `u64` private; only `beast-core` can create one from raw bits
  (`from_bits` and `bits` are `pub(crate)`,
  [ADR 0002](docs/en/decisions/0002-square-set-and-opaque-zobrist-key.md)).
- Every `u16` decodes to a valid `Move`.
- `Ply` is at most `Ply::MAX` (255), so mate scores are `32 000 - ply` and every `Score` fits in an
  `i16`.
- `Depth` and `Ply` are separate types, so remaining depth and distance from the root do not mix
  in arithmetic.
- Enums have fixed discriminants (`Color`, `PieceKind`, `Piece` = `color * 6 + kind`, `File`,
  `Rank`, `MoveKind`, `Side`), so `value as usize` indexes per-value arrays.
- Constructors, accessors and `SquareSet` operations are `const fn`; only trait impls (operators,
  `Display`, iterators) and `String`-returning methods are not.
