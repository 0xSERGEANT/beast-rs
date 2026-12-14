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
| `beast-eval` | `beast-core` | lib |
| `beast-search` | `beast-core`, `beast-eval` (trait only) | lib |
| `beast-style` | `beast-core`, `beast-eval`, `beast-search` | lib |
| `beast-engine` | `beast-core`, `beast-eval`, `beast-search`, `beast-style` | lib |
| `beast-uci` | `beast-engine` | lib + bin |
| `beast-arena` | `beast-core`, `beast-engine` | bin |
| `xtask` | — | bin |

## Fuzzing

`fuzz/` is not a member of the workspace: it is a workspace of its own whose
`rust-toolchain.toml` names a nightly of a fixed date, which the libFuzzer flags of `cargo-fuzz`
need, while the workspace stays on stable
([ADR 0028](docs/en/decisions/0028-fuzzing-toolchain-and-short-run.md)). It depends only on
`beast-core`, `beast-uci` and `libfuzzer-sys`.

| File in `fuzz/` | What it checks |
| --- | --- |
| `fuzz_targets/from_fen.rs` | `from_fen` never panics, and an accepted position prints a FEN that reads back as the same position |
| `fuzz_targets/parse_uci_move.rs` | `parse_uci_move` never panics in three fixed positions, and an accepted move is legal and prints as its input |
| `fuzz_targets/parse_san.rs` | `parse_san` never panics in four fixed positions, and an accepted move is legal |
| `fuzz_targets/uci_command.rs` | the UCI parser and the FEN repair never panic, a line reads as the same command whatever whitespace separates its words, and a repaired FEN needs no more repair |

`cargo xtask fuzz-smoke` lints the targets with that nightly and runs each one from an empty corpus
in `target/fuzz-smoke/` with a fixed libFuzzer seed and a fixed number of runs, so every run of one
commit checks the same inputs. `cargo xtask verify` checks the formatting of `fuzz/`, which needs
no nightly.

## Layer 0: domain types

`crates/beast-core/src/types/` (`beast_core::types`) holds chess concepts as newtypes and enums;
nothing in it knows how the board is stored. One file per concept: `color.rs`, `piece.rs`,
`square.rs` (`Square`, `File`, `Rank`), `square_set.rs`, `moves.rs` (`Move`, `MoveKind`,
`MoveList`), `castling.rs` (`CastlingRights`, `Side`, and the crate-internal `CastlingPath`), `score.rs`, `tapered.rs` (`Phase`,
`TaperedScore`), `depth.rs` (`Depth`, `Ply`), `key.rs` (`Key`, the Zobrist key that only
`beast-core` builds and that reads back as bits through `get`;
[ADR 0024](docs/en/decisions/0024-zobrist-key-newtype.md)).

Tests live next to the code, in a `#[cfg(test)] mod tests` at the end of each file. Property tests
of every crate take their configuration from `crates/beast-core/src/test_support.rs`: a fixed
seed, so every ordinary run checks the same cases, unless `PROPTEST_RNG_SEED` names another, and
no `proptest-regressions` files; a case a property test finds becomes a named unit test
([ADR 0026](docs/en/decisions/0026-property-test-seeds-and-found-cases.md)). The same module
makes random positions by random legal games from the six perft start positions. It is compiled
for the tests of `beast-core` and, for other crates, behind the `test-support` feature that only
their `dev-dependencies` enable
([ADR 0034](docs/en/decisions/0034-property-test-support-for-every-crate.md)).
`cargo xtask proptest-random` runs the tests of the whole workspace with a new seed and prints it
first.
The helpers that tests of several files need live once, in the test-only module
`crates/beast-core/src/testing.rs`: every square and file, a square by file and rank or by name,
a position from a FEN the test knows to be valid, the Kiwipete FEN, and a ply.
That `Depth` and `Ply` do not mix is a `compile_fail` doctest on `Depth`.

Invariants:

- An invalid value cannot be constructed. Constructors from raw numbers return `Option`
  (`Square::from_index`, `File::from_index`, `Rank::from_index`, `Phase::new`, `Ply::new`), and
  `Move::new_promotion` rejects pawns and kings. `Score::cp` clamps to the centipawn range, so a
  centipawn score never reads as a mate.
- `SquareSet` keeps its `u64` private; only `beast-core` can create one from raw bits
  (`from_bits` and `bits` are `pub(crate)`,
  [ADR 0002](docs/en/decisions/0002-square-set-and-opaque-zobrist-key.md)).
- `Key` keeps its `u64` private as well: only `beast-core` creates one, and `Key::get` reads the
  bits back ([ADR 0024](docs/en/decisions/0024-zobrist-key-newtype.md)).
- Each fact of the notations is kept once: the piece letters in one table read by
  `PieceKind::letter` and `PieceKind::from_letter`, which FEN, UCI and SAN use, and the promotion
  pieces in one list that both encodes and decodes the promotion bits of a `Move`.
  `parse_uci_move` compares the fields of the legal moves, not the text `to_uci` prints.
- The squares of castling are kept once, in the `CastlingPath` table of `types/castling.rs`: for
  each color and side the king and rook squares before and after, the squares that must be empty
  and the squares the king must not pass or land on under attack. The FEN parser, the rules of a
  valid position, the move generator and make/unmake read it, so no rule of the game depends on
  the FEN parser.
- Every `u16` decodes to a valid `Move`, and `Move::from_bits`/`Move::bits` keep all 16 bits.
  Equality compares the bits, and every constructor writes 0 into the bits its kind does not use,
  so a move with stray promotion bits is never legal
  ([ADR 0025](docs/en/decisions/0025-move-equality-by-bits.md)).
- `Ply` is at most `Ply::MAX` (255), so mate scores are `32 000 - ply` and every `Score` fits in an
  `i16`. `Score::get` and `Score::from_raw` expose that value for the search, and `from_raw`
  refuses anything beyond ±32 000
  ([ADR 0041](docs/en/decisions/0041-raw-value-of-a-score.md)).
- `Depth` and `Ply` are separate types, so remaining depth and distance from the root do not mix
  in arithmetic.
- Enums have fixed discriminants (`Color`, `PieceKind`, `Piece` = `color * 6 + kind`, `File`,
  `Rank`, `MoveKind`, `Side`), so `value as usize` indexes per-value arrays.
- Constructors, accessors and `SquareSet` operations are `const fn`; only trait impls (operators,
  `Display`, iterators) and `String`-returning methods are not.

## Layer 1: board representation

Bitboards never leave `beast-core`. Every layer 1 module is `pub(crate)`, and the only public
form of a bit mask is the opaque `SquareSet`
([ADR 0002](docs/en/decisions/0002-square-set-and-opaque-zobrist-key.md)). Code above the
Position API sees no `Bitboard`, raw `u64` masks or attack tables.

| File in `crates/beast-core/` | What it holds |
| --- | --- |
| `src/bitboard.rs` | `Bitboard(u64)`: set operators, shifts, `pop_lsb`, file, rank, diagonal and dark-square masks, `line` and `between` for two squares |
| `src/attacks.rs` | knight, king and pawn attack tables; bishop and rook attacks through magic bitboards ([ADR 0004](docs/en/decisions/0004-magic-bitboards-over-pext.md)) |
| `src/attacks/reference.rs` | the same attack sets by trying every jump and walking every ray with `Square::offset`; only in tests and behind the `reference` feature |
| `src/zobrist.rs` | Zobrist keys for pieces on squares, castling rights, the en passant file and the side to move |
| `src/board_state.rs` | `BoardState`: bitboards `by_kind[6]` and `by_color[2]` plus the mailbox `[Option<Piece>; 64]` |
| `src/generator.rs` | table generation: magic search, attack sets, Zobrist keys, all from one fixed seed |
| `build.rs` | includes `src/generator.rs` and writes `attacks.rs` and `zobrist.rs` into `OUT_DIR` |

The generated tables are not in the repository; `attacks.rs` and `zobrist.rs` include them from
`OUT_DIR`. The tests include `src/generator.rs` as an ordinary module, check the generation itself,
and compare the included tables with a fresh generation.

`attacks::reference` shares no code with the generator, so it checks the tables independently: the
`attacks` tests compare the leaper tables with it on every square and the magic lookups on the empty
board, the full board and random occupancies from proptest. The `reference`
feature of `beast-core` compiles the module outside tests as well.

Invariants:

- `BoardState` keeps the bitboards and the mailbox in agreement; `BoardState::is_consistent`
  checks it, and putting a piece on an occupied square fails a `debug_assert!`.
- The same seed gives the same magics, attack tables and keys on every build.
- `attacks::reference` carries `#[expect(dead_code)]` outside tests: with the `reference` feature it
  is compiled, but only tests call it.

## Layer 2: Position API

`beast_core::position::Position` is the only boundary between the chess rules and the layers
above. Everything they learn about a position comes through its methods, in layer 0 types:
`Square`, `Piece`, `SquareSet`, `CastlingRights`, `Phase`, and the key as an opaque `Key`. The
fields of `Position` are private, so nothing above `beast-core` reaches `BoardState`, bitboards or
attack tables.

| File in `crates/beast-core/src/` | What it holds |
| --- | --- |
| `position.rs` | `Position` and `StateInfo`; board and attack queries, the king zone ([ADR 0030](docs/en/decisions/0030-king-zone-in-the-position-api.md)), the attacks of a piece after its move ([ADR 0039](docs/en/decisions/0039-attacks-after-a-move-in-the-position-api.md)), pins and checks, repetition, insufficient material, `mirrored`, `game_phase` |
| `position/fen.rs` | `startpos`, `from_fen`, `to_fen` and `FenError` |
| `position/rules.rs` | the rules of a valid position, checked in one place by `from_fen` and by the invariant check ([ADR 0018](docs/en/decisions/0018-valid-position-rules.md)) |
| `position/make.rs` | `make_move` and `unmake_move` with the `StateInfo` stack ([ADR 0005](docs/en/decisions/0005-make-unmake-with-state-stack.md)), `make_null` and `unmake_null` |
| `position/movegen.rs` | `generate::<G>` with the sealed `GenKind` categories `Captures`, `Quiets`, `Evasions`, `All`; `is_legal`, `gives_check`, `is_capture`, `is_capture_stage` ([ADR 0023](docs/en/decisions/0023-captures-category-and-capture-stage.md)), `captured_piece` |
| `position/see.rs` | `see_ge`: static exchange evaluation with x-rays and pins per side ([ADR 0007](docs/en/decisions/0007-see-in-beast-core.md), [ADR 0022](docs/en/decisions/0022-see-contract.md)); its tests compare it with a slow exchange that plays each capture with `make_move` |
| `position/notation.rs` | `parse_uci_move`, `parse_san` with the strict SAN grammar of PGN, and `MoveParseError` ([ADR 0020](docs/en/decisions/0020-strict-move-notation.md)) |
| `position/differential.rs` | test only: the differential test against `shakmaty` ([ADR 0006](docs/en/decisions/0006-legal-move-generation-by-category.md)) |

`make_move` pushes the current `StateInfo` (key, castling rights, en passant square, halfmove
clock, fullmove number, checkers and the last change) on `history`, and `unmake_move` pops it, so
it takes no arguments and can only take back the last move. The last change is one of three
values: the position was set up, a null move, or a move with the piece it captured. Taking back a
change of another kind, moving from a square without a piece of the side to move and a null move
in check panic in every build; checks that cost a move generation stay `debug_assert!`, and
`cargo xtask verify` also runs the tests of `beast-core` in a release build so the first kind is
tested where `debug_assert!` is off
([ADR 0021](docs/en/decisions/0021-undo-record-and-misuse-checks.md)). A null move changes neither
move counter. The key is updated incrementally. The en passant square is kept only when a capture
on it is legal
([ADR 0015](docs/en/decisions/0015-en-passant-square-only-when-capture-is-legal.md)), and
`is_repetition` counts one repetition inside the search tree and two before its root
([ADR 0016](docs/en/decisions/0016-repetition-once-in-tree-twice-before-root.md)). It looks back
no further than the halfmove clock and the last null move; a property test compares it with a
search through the whole history that takes back each move and compares the FEN fields, so the
clock bound is shown to be only an optimization.

The generator returns legal moves only
([ADR 0006](docs/en/decisions/0006-legal-move-generation-by-category.md)): pinned pieces move
along the pin line, in check other pieces move onto the checking line, and king moves and en
passant captures are tested against the attacks after the move. `Captures` holds every capture
and the queen promotions, `Quiets` everything else, so the two never overlap and together give
`All`; `Evasions` is `All` for a side in check
([ADR 0017](docs/en/decisions/0017-contents-of-move-categories.md)). `is_legal` checks a move
from outside the generator against the generated list, and `make_move` asserts it in debug
builds.

Invariants (section 7 of the design doc), checked with `debug_assert_eq!` after every change and
by tests. The check returns the first invariant it finds broken (board, a rule of ADR 0018, en
passant, key, checkers, in this order) and the assertion prints the FEN; a unit test breaks each
one in a copy of a valid position and expects exactly that invariant:

- `make_move(m)` followed by `unmake_move()` restores the position bit for bit, key included.
- The incrementally updated key equals the key computed from scratch.
- The bitboards and the mailbox describe the same placement.
- The position satisfies the rules of a valid position, in this order: one king per side, no pawn
  on the first or eighth rank, at most eight pawns and extra pieces per side, the side not to move
  not in check, castling rights with their king and rook in place, an en passant square behind a
  pawn that has just made a double step
  ([ADR 0018](docs/en/decisions/0018-valid-position-rules.md)). `from_fen` reports the first rule
  broken, and the invariant check calls the same function, so no valid position overflows the
  256 moves of a `MoveList`.
- `from_fen(to_fen(p)) == p`; equality compares what FEN records and ignores the history, so
  `p == q` exactly when `to_fen(p) == to_fen(q)`, which a proptest checks on copies of random
  positions with one FEN field changed. Both move counters live in `StateInfo` and saturate at
  65535, so this holds at their limits too.
- `from_fen` accepts only the form `to_fen` prints, so `to_fen(from_fen(s)) == s` for every
  accepted `s`, except that an en passant square without a legal capture becomes `-`
  ([ADR 0019](docs/en/decisions/0019-canonical-fen-and-saturating-counters.md)).

Besides the unit tests of each file, a proptest in `position/movegen.rs` plays random games from
fixed positions with a fixed seed and checks every invariant above in each position, together
with the categories and `gives_check`. The tests that take moves back compare a test-only
snapshot of every field of `Position`, which names each field, so a field added later is compared
as soon as it compiles.

The differential test in `position/differential.rs` plays random games from the same six perft
positions in `beast-core` and in the `shakmaty` crate, and checks positions chosen for one rule
each. In every position both must agree on the FEN, check, insufficient material and the set of
legal moves; for every legal move on `gives_check` and `is_capture`; and the SAN that `shakmaty`
writes for each move must read back through `parse_san` as the same move. `shakmaty` is a
dev-dependency of `beast-core` (licensed GPL-3.0-or-later), so it is linked only into test
binaries, never into the engine.

`cargo xtask coverage` measures the coverage of the tests of `beast-core`, `beast-eval`,
`beast-search` and `beast-style` with `cargo-llvm-cov` on the stable toolchain, reports it per file
and per crate, and fails when a crate covers less than 90% of its lines; `build.rs` and the attack
tables and Zobrist keys it generates into `OUT_DIR` are outside the metric
([ADR 0029](docs/en/decisions/0029-coverage-with-cargo-llvm-cov.md),
[ADR 0069](docs/en/decisions/0069-coverage-threshold-and-bug-lab.md)). The numbers count the test
modules too, which live in the same files, and code that only runs at compile time, such as the
`const` table of `CastlingPath`, shows as missed.

`buglab/` holds 27 patches, each a typical engine defect written against the commit on its `Base:`
line: en passant, castling rights, the Zobrist key, promotions, the clocks, pins, checks and
castling in the move generator, the static exchange, FEN, insufficient material, the mirrored
piece-square tables, and the stalemate, repetition and fifty-move rules of the search.
`cargo xtask buglab` applies each to a clean worktree of `HEAD` and requires a failing test of the
crate it changes; the defects and the tests that caught them are listed in
[docs/en/results.md](docs/en/results.md)
([ADR 0069](docs/en/decisions/0069-coverage-threshold-and-bug-lab.md)).

`cargo xtask mutants` runs `cargo-mutants` on the four crates and requires at least 85% of the
viable mutants of `beast-core` and `beast-eval` to be killed, caught by a failing test or by a
timeout, while it only reports `beast-search` and `beast-style`; every mutant that survives is
classified as a gap, closed by a test, as equivalent or as acceptable in
[docs/en/results.md](docs/en/results.md)
([ADR 0070](docs/en/decisions/0070-mutation-testing.md)).

`crates/beast-core/tests/perft.rs` counts the leaves of the legal move tree through the public
API and compares them with the Chess Programming Wiki values for the starting position, Kiwipete
and positions 3 to 6: depths 1 to 5 in every test run, and the same positions mirrored at depth 4.
The depth 6 tests are `#[ignore]`d with a reason and run in release with `cargo xtask perft-deep`,
a separate CI job; position 5 has no reference value at depth 6.

## Layer 3: evaluation

`crates/beast-eval` (`beast_eval`) scores a position for the search. The trait `Evaluator`, a
score from the side to move, is all the search will see of it
([ADR 0003](docs/en/decisions/0003-static-dispatch-search-knows-only-traits.md)). Everything else
is behind the feature `classical`, on by default, which also brings in `serde` and `toml`; without
it the crate is the trait alone, and `cargo xtask verify` lints that build too. The evaluation
reads the position only through the Position API and `SquareSet`.

| File in `crates/beast-eval/` | What it holds |
| --- | --- |
| `src/lib.rs` | the `Evaluator` trait |
| `src/classical.rs` | `ClassicalEval`: every term for each color, recomputed for every position ([ADR 0008](docs/en/decisions/0008-evaluation-from-scratch.md), [ADR 0011](docs/en/decisions/0011-classical-evaluation-without-nnue.md)), `evaluate_traced`, and `set_own_side`, the side whose king attack takes the own attack weights ([ADR 0057](docs/en/decisions/0057-own-king-attack-weights.md)) |
| `src/classical/trace.rs` | `Term` and `EvalTrace`: the contribution of each term for each color, from which the score is computed |
| `src/classical/params.rs` | `EvalParams`, `MaterialParams`, `PsqtParams`, `SquareTable`, `MobilityParams`, `PawnParams`, `KingSafetyParams`, `AttackWeights`, `InitiativeParams`, their TOML form and `ParamsError` ([ADR 0031](docs/en/decisions/0031-toml-form-of-eval-params.md)) |
| `src/classical/material.rs` | the piece values and the bishop pair |
| `src/classical/psqt.rs` | the piece-square tables, read mirrored for Black |
| `src/classical/mobility.rs` | mobility: the attacked squares of knights, bishops, rooks and queens without own pieces and not attacked by enemy pawns |
| `src/classical/pawns.rs` | isolated, doubled and passed pawns, the last by rank from the pawn's own side |
| `src/classical/king_safety.rs` | the attack on the enemy king zone of `Position::king_zone`, counted for the attacker with the attack weights or the own attack weights, and the pawn shield one and two ranks ahead of the king |
| `src/classical/initiative.rs` | the initiative terms: developed knights and bishops, open files at and next to the enemy king, own pawns storming them on ranks 4 to 6, and the number of pieces attacking the enemy king zone ([ADR 0055](docs/en/decisions/0055-initiative-terms.md)) |
| `src/classical/symmetry.rs` | test only: property tests on random positions that a position and its mirror get the same score and every term swaps colors, under initiative weights other than 0 and with the own side swapped too, and that equal own attack weights keep the evaluation symmetric |
| `src/classical/relations.rs` | test only: the signs of the weights and of each term, and relations between terms on chosen positions |
| `params/default.toml` | the default weights: PeSTO's piece values and tables, weights chosen by hand for the other terms ([ADR 0032](docs/en/decisions/0032-source-of-the-initial-weights.md)), own attack weights equal to the attack weights, and initiative weights of 0 |

The terms follow [ADR 0033](docs/en/decisions/0033-definitions-of-the-evaluation-terms.md):
material, piece-square tables, mobility, isolated, doubled and passed pawns, the attack on the
king zone, the pawn shield and tempo, and [ADR 0055](docs/en/decisions/0055-initiative-terms.md):
development, open lines, pawn storm and attackers, each a `TaperedScore` per color and a `Term`
of its own in the trace. The initiative weights are 0 by default, so the classical engine does
not use them; a style profile writes its own. With an own side set, the attack of that side
takes `KingSafetyParams::own_attack` and the evaluation is no longer symmetric between the
colors; without one, or with own attack weights equal to the attack weights, it is. `EvalTrace::score`
takes White minus Black, blends it by `Position::game_phase` and negates it when Black is to move,
and `evaluate_traced` returns that score with the trace, so the two cannot disagree.

In TOML a weight is `[mg, eg]`, the passed pawn bonus a list of six such pairs for ranks 2 to 7,
the attackers weight a list of five such pairs for 0 to 4 or more attackers, the own attack
weights a table `[king_safety.own_attack]` of the four piece kinds, and a piece-square table is two boards, `mg` and `eg`, of eight rows
from rank 8 down to rank 1, as White sees the board. Every structure rejects unknown keys and
requires every key, and a list of the wrong length is an error rather than cut short.
`EvalParams::default()` parses `params/default.toml`, which `include_str!` builds into the crate.

The property tests take their configuration and their random positions from
`beast_core::test_support`, which the `dev-dependencies` of `beast-eval` turn on with the
`test-support` feature
([ADR 0034](docs/en/decisions/0034-property-test-support-for-every-crate.md)), so
`cargo xtask proptest-random` runs them with the same seed as the tests of `beast-core`.

## Layer 4: search

`crates/beast-search` (`beast_search`) is `Searcher<E: Evaluator, P: SearchPolicy>`
([ADR 0003](docs/en/decisions/0003-static-dispatch-search-knows-only-traits.md)). It depends on
`beast-eval` with `default-features = false`, so it sees only the `Evaluator` trait;
`cargo xtask verify` runs `cargo check -p beast-search` on its own, which fails if the search ever
names `ClassicalEval`. The search reads the position only through the Position API.

| File in `crates/beast-search/src/` | What it holds |
| --- | --- |
| `lib.rs` | the public API |
| `policy.rs` | `SearchPolicy`, `MoveFacts` and `ClassicalPolicy` |
| `driver.rs` | `Searcher`, `Limits`, `SearchResult`, `IterationInfo`, `SearchObserver`, and iterative deepening |
| `pvs.rs` | principal variation search, the limits of one search, draws by the rules, mate scores, null-move and futility pruning, and late move reductions |
| `qsearch.rs` | the quiescence search |
| `tt.rs` | the transposition table |
| `ordering.rs` | `MovePicker`, the order of the moves of a node, and whether a move came from its quiet stage |
| `tables.rs` | the killer moves, the history, and every table of a searcher together |
| `tactics.rs` | test only: mates in one to three moves and tactics, against an exhaustive search for mates that uses only the move generator; a mate is found at its own depth without pruning, and at most two plies deeper with the classical policy, whose reductions search some mating lines shallower |
| `testing.rs` | test only: an evaluation by material alone, a policy that records its calls and returns configured answers, `NoPruning`, the classical policy with every pruning refused, and an observer that keeps every report |

`SearchPolicy` is the extension point through which a style changes the search: every method has
the default of the classical engine, so `ClassicalPolicy` holds no code, and a style overrides
only what it changes. The search asks it for the score of a draw, with the side to move at the
root, and negates that score where the other side moves
([ADR 0038](docs/en/decisions/0038-draws-draw-score-and-quiescence.md)). Where it prunes, it
passes `MoveFacts`, which it computes before making the move: whether the move captures, gives
check, keeps its material by SEE, and attacks the opponent's king zone, the last by
`Position::attacks_after`
([ADR 0039](docs/en/decisions/0039-attacks-after-a-move-in-the-position-api.md)); the policy never
sees the position. `qsearch_see_threshold` decides the SEE pruning of the quiescence search, and
`allow_null_move`, given the depth left since a null move plays no move, decides null-move pruning,
`allow_futility`, given the facts of a quiet move and the depth left, decides futility pruning,
and `lmr_adjustment`, given the same, adds plies to a late move reduction or, when negative, takes
them away ([ADR 0051](docs/en/decisions/0051-policy-hooks-for-pruning.md)); the facts of a quiet
move are computed at most once, and only when one of these considers it. The test policy cancels
every reduction with the lowest adjustment. A test policy that refuses every
pruning visits the nodes that the search visited before pruning, counted then, so each heuristic
is shown to stay out of the way when the policy says no.

`Searcher::search` deepens one ply at a time and reports every completed iteration to its
`SearchObserver`; the result is that of the last completed iteration
([ADR 0035](docs/en/decisions/0035-search-limits-nodes-and-result.md)). A node is the root and
every position reached by a move. The node limit is checked before every node, so a node-limited
search visits exactly that many nodes and is reproducible
([ADR 0010](docs/en/decisions/0010-single-threaded-deterministic-search.md)); the `stop` flag and
the move time are read every 1024 nodes. Depth 1 runs without limits, so a root with a legal move
always has a best move, and a root without one returns `best: None`. The first root move of each
iteration is the best of the previous one. Every node but the root is first checked for a draw by
repetition, insufficient material or the fifty-move rule; a mate on the hundredth half-move
stands. At depth zero the quiescence search takes over: out of check it stands pat on the
evaluation and tries the captures by MVV-LVA, skipping those that SEE puts below the threshold of
the policy; in check it tries every evasion, and a position without one is mate. It uses neither
the transposition table nor draw detection, and its nodes count like the others.

Null-move pruning ([ADR 0052](docs/en/decisions/0052-null-move-pruning.md)) comes after the table
probe. A node outside the principal variation, not in check, not reached by a null move, with at
least 3 plies left and a knight, bishop, rook or queen of the side to move, whose beta is no mate
score and whose static evaluation is at least beta, asks `allow_null_move`; if allowed, it passes with `make_null`, counted as a
node, and searches the position with the null window just below beta to the depth left less
1 + R, R = 3 + depth / 4, which reaches the quiescence search at depth zero or below. A score of at
least beta ends the node, with beta in place of a mate score since a pass proves no mate, and
nothing is stored in the table; a lower score lets the node search its moves as before. Pawn
endings never pass, which keeps their zugzwangs; a zugzwang with pieces on the board can still
mislead the search.

Futility pruning ([ADR 0053](docs/en/decisions/0053-futility-pruning.md)) decides once per node,
before its moves: a node outside the principal variation, not in check, with 1, 2 or 3 plies left,
is futile when its static evaluation plus 150, 300 or 450 centipawns is at most alpha. The static
evaluation is computed at most once per node, for whichever pruning needs it first. A futile node
skips every quiet move after the first move it searches, unless the move gives check or
`allow_futility` refuses; captures and queen promotions, the moves of the capture stage, are never
skipped. A skipped move is not searched: it neither counts as the first move nor loses history when
a later move fails high, and the node returns the best score of the moves it searched.

Late move reductions ([ADR 0054](docs/en/decisions/0054-late-move-reductions.md)) apply at a node
with at least 3 plies left that is not in check, to a move after the first that comes from the
quiet stage of `MovePicker`, after the table move, the good captures and the killers, and gives no
check. The i-th move searched, counted from 1 without the skipped ones, is reduced by
⌊0.75 + ln d · ln i / 2.25⌋ plies at depth d, one less in the principal variation, plus
`lmr_adjustment`, bounded to [0, d − 2]; the formula is computed in `f64` and never comes within
10⁻⁶ of a whole number for a depth and an index up to 255, so the bench is the same on every
machine. A move with a reduction above zero is searched first with the null window above alpha to
that many plies less; if it scores above alpha, it is searched as before, with the null window at
full depth and then the full window when that lands inside it. A reduction of zero is the search
without the heuristic.

`Searcher::new` takes the size of the transposition table in megabytes: the largest power of two of
12-byte entries that fits, found by the low bits of the key and checked by its high 32 bits
([ADR 0036](docs/en/decisions/0036-transposition-table-entries-and-replacement.md)). An entry is
replaced unless it holds a deeper position of the same search; mate scores are stored as their
distance from the position. Outside the principal variation, an entry searched at least as deep
ends the node when its bound settles the window. `MovePicker` yields the moves of a node in the
order of [ADR 0037](docs/en/decisions/0037-move-ordering-killers-and-history.md): the table move
when it is legal, the captures that SEE keeps by MVV-LVA, two killer moves of the ply, the other
quiet moves by history, and the captures that SEE loses, generating each stage only when it is
reached. The tables carry over to the next search, which starts a new generation of the
transposition table and forgets the killer moves; `Searcher::clear` empties them all, so a cleared
searcher repeats a search exactly.

`crates/beast-search/examples/bench.rs` is the regression bench, which `cargo xtask bench` runs in
release and CI runs as a job of its own: 12 positions, the six perft positions and six middlegame
positions, each searched to depth 6 with `ClassicalEval` and `ClassicalPolicy` and the tables
cleared before it ([ADR 0040](docs/en/decisions/0040-regression-bench-as-an-example.md),
[ADR 0042](docs/en/decisions/0042-bench-at-a-fixed-depth.md)). Its last line,
`bench: <total> nodes`, is the fingerprint of the search: the same on every machine and in debug
and release, and different after any change to the tree the search visits. `crates/beast-search/bench.txt` holds the
expected total, and `cargo xtask bench` fails, naming both numbers, when the bench prints another
([ADR 0050](docs/en/decisions/0050-bench-fingerprint-in-a-file.md)): a refactoring must leave it
alone, and a change meant to alter play writes the new total to the file and `Bench: <total>` in
its commit message. `beast-eval` with its
default features is a dev-dependency of `beast-search` for the bench alone; dev-dependencies never
reach the library, so `cargo check -p beast-search` still builds it with the trait only.

## Layer 5: style

`crates/beast-style` (`beast_style`) turns a `StyleProfile` into the two things the layers below
take, so that neither the evaluation nor the search knows what aggression is: the weights of
`ClassicalEval`, `StyleProfile::eval_params`, and `StylePolicy`, a `SearchPolicy`.
`StyleProfile::NEUTRAL` gives the default weights and the decisions of `ClassicalPolicy`;
`at_level` moves from it toward `MAX` on one axis, and `only` turns on one parameter for ablation
([ADR 0058](docs/en/decisions/0058-style-profile-format-and-levels.md)). `MAX` is 1.0, 2.0, 200, 2,
true and 50, the largest multiple of the values first chosen by hand whose Elo against level 0 is
not below −100 in short matches
([ADR 0066](docs/en/decisions/0066-calibration-of-the-max-profile.md)); the reference initiative
weights are chosen by hand and measured only through its `initiative_weight`.

| File in `crates/beast-style/` | What it holds |
| --- | --- |
| `src/lib.rs` | the public API |
| `src/profile.rs` | `StyleProfile`, `NEUTRAL`, `MAX`, `at_level`, `only`, `Component`, `eval_params`, the TOML form of a profile and `ProfileError` |
| `src/policy.rs` | `StylePolicy`, the search decisions of a profile |
| `params/initiative.toml` | the reference initiative weights, those at `initiative_weight` 1.0, chosen by hand ([ADR 0056](docs/en/decisions/0056-reference-initiative-weights.md)) |
| `tests/neutral.rs` | the differential test of the neutral profile: the searcher of `StylePolicy(NEUTRAL)` with the weights of `eval_params` and its own side set, as the engine builds it, against `ClassicalPolicy` with the default weights |

Where each parameter acts:

| Parameter | Where it acts | How |
| --- | --- | --- |
| `initiative_weight` | evaluation, `eval_params` | the initiative weights become the reference weights times the parameter, rounded |
| `king_attack_scale` | evaluation, `eval_params` | `KingSafetyParams::own_attack` becomes the attack weights times the parameter, rounded; it weighs only the attack of the side that `ClassicalEval::set_own_side` names, so the attack weights of the other side and the pawn shield, the engine's defense, stay as they are ([ADR 0057](docs/en/decisions/0057-own-king-attack-weights.md)) |
| `sacrifice_see_margin` | search, `qsearch_see_threshold` | `-margin` for a capture that hits the king zone, 0 for any other |
| `king_threat_lmr_relief` | search, `lmr_adjustment` | `-relief` for a move that hits the king zone, 0 for any other |
| `king_threat_no_futility` | search, `allow_futility` | `false` for a move that hits the king zone when set |
| `contempt` | search, `draw_score` | `-contempt` for the engine's side, the side to move at the root |

The differential test searches sixteen positions, the twelve of the regression bench and four
more, to 10 000 nodes each, one after another with the tables carried over and then a second time
with warm tables, and 64 random positions of `beast_core::test_support` to 2 000 nodes with new
searchers. Every iteration, its depth, score, nodes and principal variation, and the result, the
move, score and nodes, must be equal, so every difference in the experiments comes from the
profile. Since the static exchange counts in the piece values of `PieceKind::value_hint`, multiples
of 100, a `sacrifice_see_margin` below 100 changes nothing.

`allow_null_move` stays at its default for every profile. A profile in TOML is one table of the six
keys; every key is required, an unknown key is an error, and so are a number that is not finite and
a negative value of any parameter but `contempt`.

## Layer 6: engine

`crates/beast-engine` (`beast_engine`) is the composition root: the one crate that names concrete
implementations. `Engine` plays `Searcher<ClassicalEval, StylePolicy>`: the default weights
changed by `StyleProfile::eval_params` of its style, and the `StylePolicy` of the same profile
([ADR 0043](docs/en/decisions/0043-engine-of-the-mvp.md)). `EngineConfig` holds the starting style,
`StyleProfile::NEUTRAL` by default, which is the classical engine, the time policy and the hash
size; its book field arrives with the book. Before each search the engine makes the side to move
at the root the own side of the evaluation through `Searcher::eval_mut`, so that
`king_attack_scale` weighs only its attack
([ADR 0057](docs/en/decisions/0057-own-king-attack-weights.md)).

| File in `crates/beast-engine/src/` | What it holds |
| --- | --- |
| `lib.rs` | the public API |
| `engine.rs` | `Engine`, `EngineConfig`, `PositionError` and `SearchHandle` |
| `time.rs` | `TimePolicy`, `GoRequest`, and the limits of a search for a request |
| `options.rs` | the `spin` options `Hash`, `NodesPerMove` and `Aggression`, their bounds, the `string` option `StyleFile`, and `OptionError` |

`Engine::go` runs the search on a thread of its own and returns a `SearchHandle`; the searcher
sits behind a mutex that the thread holds for the whole search, so `set_option` and `new_game` wait
for it, and `stop` sets the flag the search reads. The search itself stays single-threaded.
`set_position` is atomic: a FEN or a move that fails leaves the engine without a position, and `go`
then ends at once without a move, as it does at a mated or stalemated root, so the engine never
answers with a move of a position the GUI does not have. The search tables carry over from one
search to the next; `new_game` clears them, and so does `Hash`, which makes a new searcher of the
same style.

`Aggression` (0 to 100) sets the profile `StyleProfile::at_level(value / 100)`, and `StyleFile` the
profile read from its file, or that of the current `Aggression` when it is set empty or to
`<empty>`; the option set last decides. A new profile makes a new searcher, so the tables are
cleared. A style file that cannot be read or is not a valid profile is refused with the kind of
the I/O error or the error of the profile on one line, and the style and the tables stay as they
were ([ADR 0059](docs/en/decisions/0059-style-options-of-the-engine.md)). `tests/styles/` holds the
profiles of these tests.

A request's own `depth`, `nodes` or `movetime` limit the search exactly; `infinite` and `ponder`
search until `stop`; otherwise the time policy decides: 50 ms per move by default, never more than
a twentieth of the side's own remaining time, or a fixed node count when `NodesPerMove` is above 0
([ADR 0044](docs/en/decisions/0044-time-policy-and-go-limits.md)).

The engine re-exports the few types of the lower crates that the protocol layer reads from a
search: `Depth`, `Move`, `IterationInfo`, `SearchObserver` and `SearchResult`, so that `beast-uci`
depends on `beast-engine` alone. It also re-exports `StyleProfile` and `Component`, the types of
`EngineConfig::style`, so that `beast-arena` plans the profiles of the engine without a dependency
on `beast-style` ([ADR 0060](docs/en/decisions/0060-arena-crate-and-one-command.md)).

## Layer 7: UCI

`crates/beast-uci` (`beast_uci`) speaks the UCI protocol
([ADR 0045](docs/en/decisions/0045-uci-parser-and-session.md)); the binary `beast-uci` is the
engine a GUI starts.

| File in `crates/beast-uci/src/` | What it holds |
| --- | --- |
| `lib.rs` | the public API |
| `parser.rs` | `parse`, from a line to a `Command` with its `GoParams`, and `repair_fen` |
| `session.rs` | `Session`, which handles one `Event` at a time, and `run`, which feeds it stdin |
| `main.rs` | the binary: a session of the default engine on stdin and stdout |

`parse` is a pure function, a fuzz target: it skips words before a known command and unknown
words inside one, and checks neither FENs nor moves. `run` starts a thread that reads the lines of
the input into a channel; each search sends its reports and its end to the same channel, so the
session prints in the order things happen and answers `isready` and `stop` while a search runs.
The commands that change what a search uses, `position`, `setoption` and `ucinewgame`, wait in the
session until the running search ends and apply right after its `bestmove`: the engine methods
they call would otherwise block the session on the searcher, and a `stop` could not arrive. A
`go` during a search is refused with an `info string`, as is every error; `quit` and the end of
the input stop the search, print its `bestmove` and end the session.

`crates/beast-uci/tests/sessions.rs` replays the recorded sessions in
`crates/beast-uci/tests/sessions/`
([ADR 0046](docs/en/decisions/0046-recorded-session-tests.md)): in each file a line `> text` is
sent to the engine, the lines `< text` after it are what the engine must print before the next
line is sent, and empty lines and lines starting with `#` are comments. The runner plays each file
with a new engine in the same process and, after every line, handles the events of a running
search until its `bestmove`, so every answer has a fixed place. It removes the values of `time`
and `nps` from the `info` lines of a search before the comparison; everything else, node counts
included, must match. It refuses a `go` that is not limited by nodes or depth, its own or that of
`NodesPerMove`. A failure names the first line whose answer differs and prints the whole session
as the engine played it, in the same format, so a change that is meant to change the search is
recorded again by copying it.

| Session in `tests/sessions/` | What it covers |
| --- | --- |
| `handshake.txt` | `uci`, `isready`, and the lines that print nothing: `debug`, `register`, unknown text |
| `startpos.txt` | `ucinewgame`, `startpos` with and without moves, `go depth` and `go nodes` |
| `fen.txt` | a FEN with moves, and the three repaired FEN forms |
| `errors.txt` | a bad FEN, an illegal move and `0000`, each followed by `bestmove 0000`; a good `position` after them; refused options |
| `terminal.txt` | a mated and a stalemated root |
| `nodes_per_move.txt` | `NodesPerMove` for a `go` without limits, a `go` limit that wins over it, and `Hash`, which clears the tables |
| `new_game.txt` | tables that carry over between searches, and `ucinewgame`, after which the first search repeats |
| `style.txt` | `Aggression`, a missing and an invalid `StyleFile`, the file of `MAX`, which repeats the search of `Aggression` 100, and `<empty>`, which goes back to the level |

`uci` lists the four options in their order, a `string` option with an empty default as
`default <empty>`. `tests/styles/` holds the profiles that `style.txt` reads, by a path relative to
the crate, where `cargo test` runs.
## Self-play match

`cargo xtask match` checks that the engine plays whole games under a UCI tournament manager
without breaking a rule ([ADR 0047](docs/en/decisions/0047-self-play-match-with-fastchess.md)).
It builds `beast-uci` in release and runs the fastchess executable that `FASTCHESS` names, from
the workspace root and with relative paths, as two engines, `beast-a` and `beast-b`, for ten
rounds of two games: each opening of `xtask/data/openings.epd` once with each engine as White, at
8 s + 0.08 s a move, two games at a time, without adjudication or crash recovery. The PGN goes to
`target/match/games.pgn`, which the command empties first, since fastchess appends to it; the
state that fastchess saves for a resumed run, `config.json` by default in the directory it runs
in, goes to `target/match/config.json` instead.

| File in `xtask/` | What it holds |
| --- | --- |
| `data/openings.epd` | ten positions after the main lines of well-known openings, one EPD of four fields per line |
| `data/sprt.epd` | the 1000 balanced positions of the SPRT tests, written by `cargo xtask openings` |
| `src/openings.rs` | `cargo xtask openings`, its `SplitMix64` generator, and a minimal UCI client of `beast-uci` |
| `src/self_play.rs` | the command, the arguments of fastchess, the check of the openings, and the check of the series |
| `src/pgn.rs` | the PGN reader and the judge of one game |
| `src/sprt.rs` | `cargo xtask sprt`, the build of the base version, the arguments of fastchess, and the reading of its results |
| `src/experiment.rs` | `cargo xtask experiment`, the release build and the stages of the arena |

Fastchess exits with 0 even when an engine crashes, stalls or plays an illegal move; such a game
just ends with a loss. So the verdict comes from the PGN, replayed with `shakmaty`, which shares no
code with the engine: every move must be legal SAN where it is played, and the final position must
end the game, by checkmate, stalemate, insufficient material, a hundred half-moves without a
capture or a pawn move, or a third occurrence of a position (an en passant square counts only when
a capture there is legal), with the result that ending gives in the `Result` tag and after the
moves. Every opening must appear in two games with a different White, and no game may start from
anything else. The unit tests of both files cover the openings against the named lines, every
ending, an illegal move, a game cut off, a wrong result, and a series with a missing color or a
foreign opening.

`cargo xtask openings` generates `xtask/data/sprt.epd`
([ADR 0049](docs/en/decisions/0049-balanced-positions-for-sprt.md)). A `SplitMix64` generator with
a fixed seed picks 8 legal half-moves from the start position with `shakmaty`; a candidate that ends
the game or repeats one already drawn is skipped. The candidates go in chunks of 256 to one
`beast-uci` per logical CPU, each searching after `ucinewgame` to depth 8, and a candidate whose
score is within ±50 centipawns and not a mate is kept, in the order drawn, until there are 1000.
Since every score comes from a cleared engine at a fixed depth, the file depends on the engine and
the seed only, not on the machine or the number of threads. It was generated once with the engine
before pruning and is not generated again with each heuristic, so every SPRT test starts from the
same positions; a unit test checks that it holds 1000 distinct legal positions of four fields.

`cargo xtask sprt <base-ref>` tests the working copy against an earlier version
([ADR 0048](docs/en/decisions/0048-sprt-against-the-previous-version.md)). It checks out
`<base-ref>` with `git worktree` in `target/sprt/worktree`, builds its `beast-uci` there into
`target/sprt/base-target`, removes the worktree, and refuses a revision without `beast-uci`; the
working copy is built as usual. Both executables are copied into `target/sprt/` as `base` and
`new`, and fastchess plays `new` first against `base` at the time control of `cargo xtask match`,
from the positions of `xtask/data/sprt.epd` in order with both colors, without adjudication, with
`-sprt elo0=0 elo1=5 alpha=0.05 beta=0.05 model=logistic` and at most 20 000 games, by default as
many at a time as half the logical CPUs (`--concurrency N` changes that). The output of fastchess
is shown as it comes; when it ends, the last block of results and the decision are written to
`target/sprt/<base>-<new>.txt`, named by the two commits, `-dirty` marking uncommitted changes,
next to the PGN of the same name, every game is judged like those of `cargo xtask match`, and the
command prints the line for the commit message: the hypotheses, the decision, the LLR with its
bounds, the Elo difference with its interval, and the games with wins, losses and draws of the new
version. It exits with 0 only when H1 is accepted. Its unit tests read a decided and an undecided
output, check the arguments of fastchess, and the command line.

## Experimental arena

`crates/beast-arena` is the binary `beast-arena`, which runs the experiments of section 12 of the
design doc in stages, each a subcommand that takes the experiment file
([ADR 0060](docs/en/decisions/0060-arena-crate-and-one-command.md)). It works in the current
directory, and every stage writes to `target/arena/<name>/`, named by the experiment, and reads
only what the stage before wrote there, so a stage can be repeated alone and no result is
committed.

| File in `crates/beast-arena/` | What it holds |
| --- | --- |
| `experiments/e1.toml` | E1, the aggression scale: levels 0.25, 0.5, 0.75 and 1.0 against level 0, 2000 games each |
| `experiments/e2.toml` | E2, the ablation: each of the six parameters alone at 1.0 against level 0, 1000 games each |
| `experiments/e3.toml` | E3, the opponent strength: levels 0 and 1.0 against Stockfish at `UCI_Elo` 2100, 2500 and 2650, the measured levels nearest to +200, 0 and −200 Elo from level 0, 1000 games each ([ADR 0067](docs/en/decisions/0067-stockfish-levels-of-e3.md)) |
| `experiments/e1-quick.toml`, `e2-quick.toml`, `e3-quick.toml` | E1 to E3 at a quarter of their games, 500, 250 and 250 per match, the runs of the results ([ADR 0068](docs/en/decisions/0068-quarter-scale-runs-of-e1-to-e3.md)) |
| `experiments/stockfish.toml` | the strength of Stockfish at 50 ms per move: level 0 against `UCI_Elo` 1320, 1600, 1900, 2200, 2500 and 2800, 400 games each |
| `experiments/stockfish-fine.toml` | the same around +200 and −200 Elo from level 0: `UCI_Elo` 2100, 2150, 2600 and 2650 |
| `experiments/max.toml` | the calibration of `MAX` (ADR 0066): the `MAX` of ADR 0058 moved from `NEUTRAL` by the multipliers 0.5, 1, 1.5 and 2, given as profile tables, against level 0, 400 games each |
| `src/main.rs` | the command line and the dispatch to the stages |
| `src/experiment.rs` | `Experiment`, the experiment file read and checked, with the profile of every engine |
| `src/plan.rs` | `beast-arena plan`, the `Plan` with its matches, and the profile files |
| `src/run.rs` | `beast-arena run`, the arguments of fastchess for a match, and the count of its games |
| `src/pgn.rs` | the PGN reader: the tags and the SAN moves of every game, without move numbers, comments and annotations |
| `src/metrics.rs` | `beast-arena metrics`, the replay of a game, its counts, the metrics of a match, and the two CSV files, which `games.csv` reads back from |
| `src/stats.rs` | `beast-arena stats`, the pairs and pentanomial counts, the record, the score, the Elo and the intervals, and `stats.csv` |
| `src/report.rs` | the five charts of a plan, grouped by opponent, and `report.html` with its style, its theme switch and its table |
| `src/svg.rs` | `Chart`, a horizontal bar chart of grouped rows with whiskers, the variables of the light and the dark theme, and the rules of a chart |
| `src/hand_picked.rs` | the tests of every metric on the hand-picked games and of the statistics on synthetic matches, built only for `cargo test` |
| `tests/data/*.pgn` | the hand-picked games, one file per metric, whose counts the doc comment of each test works out by hand |

An experiment file names the experiment, its research questions, the games of a match, the
positions, the seed of fastchess, the games played at once, the time per move and its margin, and
two lists: the configurations, each a `level` of `StyleProfile::at_level`, a component `only`
at a `level` of `StyleProfile::only`, or a table `profile` of the six keys of a profile, read by
`StyleProfile::from_toml` as a `StyleFile` is, and the opponents, each a `level` of the same
engine or a `stockfish_elo`. A key that is missing or unknown, an odd number of games, a level
outside [0, 1], an unknown component, a configuration without exactly one of `level` and `profile`
or with `only` beside `profile`, a profile table that a `StyleFile` could not be, an opponent
without exactly one kind, and a name used twice or not made of letters, digits, `-`, `_` and `.`
are refused ([ADR 0061](docs/en/decisions/0061-experiment-format-and-plan.md),
[ADR 0065](docs/en/decisions/0065-explicit-profiles-in-experiments.md)).

`beast-arena plan <experiment.toml>` checks that the positions file holds a position for every
pair of games and writes `plan.toml`, every configuration against every opponent with its games,
profile files and PGN, and `profiles/<name>.toml`, the profile of every engine.
`beast-arena run <experiment.toml> [--engine <path>]` reads that plan and has the fastchess of
`FASTCHESS` play each match in turn: the configuration with its profile as `StyleFile` against
the opponent, the engine with its profile or the Stockfish of `STOCKFISH` with
`UCI_LimitStrength=true`, its `UCI_Elo`, one thread and 16 MB of hash; both at `st` of the time per
move with its margin, the first `games / 2` positions of the file in order, each twice with the
colors swapped, `-srand` of the seed, the PGN in SAN to `<match>.pgn` after removing an earlier
one, and the state of fastchess to `<match>.json`. The engine is `target/release/beast-uci` unless
`--engine` names another, relative to the current directory. The unit tests read the three
experiments against section 12 and its 20 000 games, the calibration of `MAX` against the multiples
of `MAX`, the measurements of Stockfish against the levels of E3, the quarter-scale experiments against their full ones, refuse every bad experiment, read a profile
table and refuse it beside `level` or `only` and as a `StyleFile` would be refused, check the plan,
the profile file of a table, its files and the fastchess arguments against the engine and against Stockfish, and the command
line.

`beast-arena metrics <experiment.toml>` reads the PGN of every match of the plan and replays each
game from its `FEN` tag through `Position`, the moves read with `parse_san`; a move that does not
parse or is not legal stops the stage with the PGN, the game and the move, and a game without a
result, `*`, is replayed and then left out
([ADR 0062](docs/en/decisions/0062-style-metrics-and-csv.md)). The side of the configuration comes
from the `White` and `Black` tags, which must name the configuration and the opponent of the
match. Only the moves of the configuration count: a sacrifice is a move for which
`see_ge(mv, -100)` is false before it is made, so castling, en passant and promotions never are,
and after each of them the king pressure counts its knights, bishops, rooks and queens that attack
a square of the enemy `king_zone`, the pieces of the attackers term. `games.csv` has a row per
game: the match, the configuration, the opponent, the round, the color, the score of the
configuration, the plies, its moves, its sacrifices and the sum of its king pressure counts.
`metrics.csv` has a row per match: the games, the games left out, the sacrifice rate and the king
pressure per move, the share of decisive games and the plies per game, to six decimals. The unit
tests read games as fastchess writes them and refuse malformed ones, count a queen given away, a
pawn left to be taken, the pressure on the enemy king only and the side of either color, refuse a
bad move, a foreign engine and a bad round, and check the metrics of a match and both CSV rows.

`beast-arena stats <experiment.toml>` reads `games.csv` back
([ADR 0063](docs/en/decisions/0063-pentanomial-statistics-and-charts.md)). The games of a match
pair by their round: a round of two games with different colors is a pair, a round of one game, as
at the end of a stopped match, is left out, and any other round stops the stage. The pentanomial
counts are the pairs by their score for the configuration, 0, 0.5, 1, 1.5 or 2, the `LL`, `LD`,
`DD` or `WL`, `WD` and `WW` of fastchess. With `N` pairs, the pair scores halved to [0, 1], their
mean `μ` and their variance `σ²`, the score is `μ ± 1.96 · σ / √N` bounded to [0, 1], and the Elo
of a score `s` and of each bound is `−400 · log10(1 / s − 1)`, minus or plus infinity at 0 or 1.
The sacrifice rate and the king pressure are ratios of sums over the moves, so their interval is
that of a ratio estimator with the games as clusters, `R ± 1.96 · √(Σ(y − R·x)² / (n − 1) / n) / x̄`;
the decisiveness and the game length are means over the games, `mean ± 1.96 · s / √n`; both use
every measured game, and with one game their bounds are NaN. `stats.csv` has a row per match: the
pairs, the rounds left out, the five pentanomial counts, and the score, the Elo and every metric,
each with its low and high bound, to six decimals, `inf` and `-inf` for an infinite Elo.

The charts `elo.svg`, `sacrifice_rate.svg`, `king_pressure.svg`, `decisiveness.svg` and
`length.svg` follow [ADR 0064](docs/en/decisions/0064-styled-charts-and-html-report.md). Each has a
title and a subtitle with the experiment, the interval and the games per match; its rows are
labeled by configuration, under a heading per opponent when the experiment has several, banded and
lit under the pointer. A bar runs from the zero baseline with a rounded end, its 95% interval is a
whisker, and a column at the right gives the value and, muted, its interval; an infinite value runs
to the edge, and an even Elo prints as 0.0 rather than -0.0. The Elo bars are blue above zero and
orange below, the metrics blue. Every color is a variable of the light theme, on white, or the dark
one, on `#191919`, with its own blues, orange and grid; a standalone SVG takes the theme from
`prefers-color-scheme` and has a native tooltip per bar. `report.html` is one page with no external
resource: a header with the experiment, its research questions and the facts of its plan, the Elo
chart under "Strength", the four metric charts under "Style", and a table of every match with the
games won, drawn and lost, the pentanomial counts, the score, the Elo with a marker of its sign and
every metric, each value over its interval. The charts are inline and take the colors of the page;
a switch of Auto, Light and Dark sets `data-theme` on the page and is kept in `localStorage`, a
tooltip follows the pointer over a bar, and the page prints in the light theme.

The unit tests check the score of four known pentanomial counts and the Elo of known
scores and bounds, worked out by hand, the bounds held to [0, 1], the pairing and its refusals, a
known ratio and mean interval and their NaN bounds, a whole `stats.csv` row and its infinite Elo,
the files of a run from a `games.csv`, the bars, axes, ticks, outlines, groups, bands, coloring
and themes of a chart, every chart of a plan with one or several opponents, and the header, the
sections, the table, the themes and the switch of the report, which loads nothing from elsewhere.

Each metric is also tested on games picked by hand in `crates/beast-arena/tests/data/`, one file
per metric, with its counts worked out in the doc comment of the test before the code ran on them.
`sacrifices.pgn` holds a Greek gift, the exchange given with Black, a pawn left to be taken, which
is exactly −100 and so no sacrifice, en passant, a promotion taken at once and castling, which never
are, and a queen given by the opponent, which does not count for the configuration. `king_pressure.pgn`
counts a rook, a queen and the knights move by move, and a pawn and a king that never count.
`decisiveness.pgn` has a game won, lost and drawn with either color, and `length.pgn` the plies
from the start position, from a position with Black to move, from a FEN at move 40 and of a game
without a move; a game without a result is left out in two of them. The statistics are tested on
synthetic matches of 1000 and of 30 pairs with known pentanomial counts and known counts per game,
read back through `games.csv`, whose score, Elo and metric intervals are given to nine decimals as
the formulas of ADR 0063 give them, worked out apart from this code, and on two sweeps with an
infinite Elo.

`cargo xtask experiment <experiment.toml>` builds `beast-uci` and `beast-arena` in release and runs
`plan`, `run`, `metrics` and `stats` on the experiment from the workspace root.
