# Design Doc: beast-rs — a chess engine with a parameterized playing style

Status: Accepted

## 1. Context and Goals

The project is a UCI chess engine written in Rust with a configurable playing style, ranging from classical and materialistic to aggressive, where initiative and the attack on the king outweigh material.

The style is set by an aggression coefficient from 0 to 1 that controls six evaluation and search parameters. At level 0 the engine plays classically. The higher the level, the more weight dynamic factors receive and the less the search prunes moves that threaten the king. The engine plays a sacrifice only when the search confirms compensation.

The goal is to measure how aggression affects playing strength and style, and to demonstrate the reliability of the implementation through testing. The main deliverable is not a rating but a reproducible experiment with statistically sound conclusions.

**Research Questions**

1. RQ1. How does the engine's strength change as the aggression coefficient increases from 0 to 1? The measure is the Elo difference relative to level 0 with a 95% confidence interval.
2. RQ2. Is the aggression coefficient reflected in style metrics: sacrifice rate, king pressure, and the share of decisive games?
3. RQ3. Does the effect of aggression depend on the opponent's strength? The opponent is Stockfish, limited via `UCI_Elo` at three levels.

## 2. Project Scope

Functionality is divided into three tiers: MVP, minimal heuristic set, and nice to have. The first two are mandatory and have completion criteria; the third is pursued only if time allows. Items the project deliberately excludes are listed separately.

**MVP**

1. **Move Generation:** magic bitboards, legal moves, agreement with reference perft values.
2. **Position API:** make/unmake with incremental Zobrist hashing, FEN, SEE; bitboards are hidden from the upper layers.
3. **Search:** iterative deepening, PVS, transposition table, quiescence search, move ordering (TT move, MVV-LVA, killer moves, history).
4. **Evaluation:** tapered evaluation with material, PSQT, mobility, pawn structure, and king safety; per-term breakdown via `EvalTrace`.
5. **UCI protocol:** core commands, fixed time per move, and a deterministic node-limited mode.
6. **Test harness:** perft, differential testing against `shakmaty`, proptest, fuzzing, coverage measurement, and an architecture test in CI.

**Completion criterion.** The engine reliably plays games under any UCI-compatible GUI with no rule violations or critical failures. Verified by a series of matches run with `fastchess`.

**Minimal heuristic set**

1. **Pruning & Reductions:** null-move, futility, LMR, and SEE pruning in quiescence search. Each heuristic is validated by an SPRT match against the previous version. These are exactly the mechanisms the aggression profile regulates.
2. **SearchPolicy (style hook points):** the search consults the policy at every point where it prunes or reduces branches.
3. **Initiative Terms:** development lead, open lines toward the opponent's king, pawn storm, number of attacking pieces.
4. **StyleProfile (aggression profile):** six parameters (Section 10); the neutral profile reproduces the classical engine node for node.
5. **Experimental arena (beast-arena):** matches E1–E3, style metrics, Elo with a 95% confidence interval (Section 12).

**Completion criterion.** `StylePolicy` with the `NEUTRAL` profile produces the same moves, evaluation, and node counts as `ClassicalPolicy`; the `MAX` profile is calibrated; the test suite meets the targets of Section 13: coverage of at least 90%, at least 85% of mutants killed in `beast-core` and `beast-eval`, and at least 25 defects in bug-lab.

**Nice to have**

- PEXT as a second attack implementation.
- A custom opening book (Section 11).
- Search extensions (for example, for checks or attacks on the king) via a dedicated `SearchPolicy::extension` method.
- Aspiration windows.
- Weight tuning via Texel tuning.
- A pawn structure cache.
- A Lichess bot.

**Out of Scope**

- NNUE and other neural network evaluations (the style must be defined by explicit, measurable parameters; [ADR 0011](decisions/0011-classical-evaluation-without-nnue.md)).
- Multi-threaded search (it breaks the determinism required by tests and experiments; [ADR 0010](decisions/0010-single-threaded-deterministic-search.md)).
- Games against humans as evidence (a statistically significant number of games cannot be collected).
- Chess960 and other chess variants.

## 3. Architectural Principles

The key boundary in the system is the Position API. Code above it never deals with the `Bitboard` type, raw `u64` values, or attack tables. The compiler enforces this boundary through Rust's visibility rules and the split into crates, so it does not depend on developer discipline.

1. **One-way dependencies.** Each layer accesses only the public interface of the layers below it. Cyclic dependencies between crates are impossible: Cargo does not allow them.
2. **Layer boundaries coincide with crate boundaries.** Layers 0–2 are combined in the `beast-core` crate, and the bitboards inside it have `pub(crate)` visibility. Other crates simply cannot import them ([ADR 0001](decisions/0001-layer-boundaries-are-crate-boundaries.md)).
3. **A set of squares as a domain concept.** Evaluation and search work with the opaque `SquareSet` type, which supports set operations, iteration, and domain-specific shifts (for example, "one rank forward for a given color"). Its internal representation is hidden, so switching to a different board representation will not require changes in the upper layers ([ADR 0002](decisions/0002-square-set-and-opaque-zobrist-key.md)).
4. **Extensibility through traits with static dispatch.** Search is generic: `Searcher<E: Evaluator, P: SearchPolicy>`. Monomorphization eliminates the overhead, and tests can substitute their own implementations ([ADR 0003](decisions/0003-static-dispatch-search-knows-only-traits.md)).
5. **Style is described by data.** Aggressiveness is defined by the `StyleProfile` structure rather than by separate code branches. The neutral profile must reproduce the classical engine's search with no differences whatsoever ([ADR 0009](decisions/0009-style-as-data.md)).
6. **State is passed explicitly.** The transposition table and the history and killer tables belong to the search context; there are no global variables. The only exception is the immutable attack tables and Zobrist keys generated at build time.
7. **Reproducibility.** Search is single-threaded, supports node limits, and uses no randomness without a fixed seed. In node-limited mode with cleared search tables, the engine selects the same move and visits the same number of nodes for identical inputs ([ADR 0010](decisions/0010-single-threaded-deterministic-search.md)).
8. **Invariant checking.** Critical conditions (consistency of the board representations, Zobrist correctness) are checked with `debug_assert!`, and the same conditions are expressed as proptest properties in the tests.

**Architecture test.** CI checks the dependency graph between crates with `cargo xtask arch` ([ADR 0001](decisions/0001-layer-boundaries-are-crate-boundaries.md)).

## 4. Layer Overview

The engine is split into seven crates within a single Cargo workspace, and dependencies between them always point downward. Bitboards remain a private layer inside `beast-core`; all crates above it interact only with the Position API and domain types.

| Crate | Layers | Allowed dependencies | Type |
| --- | --- | --- | --- |
| `beast-core` | 0–2: domain types, bitboards, Position API | — | lib |
| `beast-eval` | 3: evaluation | `beast-core` | lib |
| `beast-search` | 4: search | `beast-core`, `beast-eval` (trait only) | lib |
| `beast-style` | 5: strategy | `beast-core`, `beast-eval`, `beast-search` | lib |
| `beast-engine` | 6: composition root | `beast-core`, `beast-eval`, `beast-search`, `beast-style` | lib |
| `beast-uci` | protocol adapter | `beast-engine` | lib + bin |
| `beast-arena` | experiments | `beast-engine`, `beast-core` | bin |

The auxiliary `xtask`, responsible for the architecture test and for running bug-lab, lives at the workspace root. It is invoked as `cargo xtask` via an alias in `.cargo/config.toml`.

```mermaid
%%{init: {"theme": "base", "themeVariables": {"fontSize": "14px", "lineColor": "#64748b", "edgeLabelBackground": "#ffffff"}, "flowchart": {"curve": "basis", "rankSpacing": 40}}}%%
graph TD
    beast_uci["<b>beast-uci</b><br/>protocol adapter"]:::adapter
    beast_arena["<b>beast-arena</b><br/>experiments"]:::adapter
    beast_engine["<b>beast-engine</b><br/>layer 6: composition root"]:::root
    beast_style["<b>beast-style</b><br/>layer 5: strategy"]:::strategy
    beast_search["<b>beast-search</b><br/>layer 4: search"]:::algo
    beast_eval["<b>beast-eval</b><br/>layer 3: evaluation"]:::algo
    beast_core["<b>beast-core</b><br/>layers 0–2: domain types, bitboards, Position API"]:::core

    beast_uci --> beast_engine
    beast_arena --> beast_engine
    beast_arena --> beast_core
    beast_engine --> beast_style
    beast_engine --> beast_search
    beast_engine --> beast_eval
    beast_engine --> beast_core
    beast_style --> beast_search
    beast_style --> beast_eval
    beast_style --> beast_core
    beast_search -.->|trait only| beast_eval
    beast_search --> beast_core
    beast_eval --> beast_core

    classDef adapter fill:#f3e8ff,stroke:#9333ea,color:#3b0764
    classDef root fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
    classDef strategy fill:#ffedd5,stroke:#ea580c,color:#7c2d12
    classDef algo fill:#dcfce7,stroke:#16a34a,color:#14532d
    classDef core fill:#e2e8f0,stroke:#475569,color:#0f172a
```


Search accesses `beast-eval` exclusively through the `Evaluator` trait; only `beast-engine` wires concrete implementations together.

```plain
beast-rs/
├── Cargo.toml              # workspace, resolver = "3"
├── .cargo/config.toml      # alias for cargo xtask
├── crates/                 # engine crates only
│   ├── beast-core/         # layers 0–2; build.rs generates magics and Zobrist keys
│   ├── beast-eval/         # layer 3; feature "classical"
│   ├── beast-search/       # layer 4
│   ├── beast-style/        # layer 5; strategy & aggression profiles
│   ├── beast-engine/       # layer 6, composition root
│   ├── beast-uci/          # protocol adapter: parser (lib) and binary
│   └── beast-arena/        # binary crate for experiments
├── xtask/                  # architecture test, bug-lab runner
├── fuzz/                   # cargo-fuzz targets
└── buglab/                 # patches with injected defects
```

## 5. Layer 0 — Domain Types (beast-core)

This layer describes chess concepts and knows nothing about how the board is stored. Each concept is a newtype or an enum, so a `Square` cannot be confused with an arbitrary `u8`, and an invalid value cannot be constructed.

| Type | Meaning | Internal representation | Key operations |
| --- | --- | --- | --- |
| `Color` | side color | enum | `!c`, `forward_rank_delta()` |
| `PieceKind` | piece type, from pawn to king | enum | `value_hint()`, `is_slider()` |
| `Piece` | piece of a given color | 12-variant enum | `color()`, `kind()` |
| `Square`, `File`, `Rank` | square, file, rank | index 0–63 / 0–7 | `from_coords`, `offset(df, dr) -> Option`, `flip_vertical()` |
| `SquareSet` | set of squares | `u64` in a private field | `&`, `\|`, `!`, `iter()`, `len()`, `contains()`, `forward(Color)`, `adjacent_files()` |
| `Move` | move together with its flags | packed `u16` | `from()`, `to()`, `promotion()`, `kind()`, `to_uci()` |
| `MoveKind` | move kind: normal, en passant, castling, promotion | enum | — |
| `MoveList` | list of moves | 256-element array with no heap allocation | `push`, `iter`, `len` |
| `CastlingRights` | available castling rights | 4 bits | `has(Color, Side)`, `remove(...)` |
| `Score` | score in centipawns or mate in N | `i32` with a separate range for mates | `mate_in(ply)`, `is_mate()`, `to_uci()` |
| `Phase` | game phase: share of remaining pieces, from middlegame to endgame | `u8` in the range 0–24 | `MIDGAME`, `ENDGAME`, `value()` |
| `TaperedScore` | pair of middlegame and endgame values | two `i32` | `+`, `*`, `taper(phase)` |
| `Depth`, `Ply` | search depth and distance from the root | `i32` / `u16` | arithmetic without mixing units |

**`SquareSet` in layer 0.** `SquareSet` preserves the speed of bitboards without exposing them ([ADR 0002](decisions/0002-square-set-and-opaque-zobrist-key.md)).

```
// beast_core::types
#[derive(Copy, Clone, PartialEq, Eq, Default)]
pub struct SquareSet(u64);            // the type is public, the bit mask is private

impl SquareSet {
    pub const EMPTY: Self = Self(0);
    pub fn file(f: File) -> Self { … }
    pub fn rank(r: Rank) -> Self { … }
    pub fn contains(self, sq: Square) -> bool { … }
    pub fn len(self) -> u32 { … }
    pub fn iter(self) -> impl Iterator<Item = Square> { … }
    pub fn forward(self, c: Color) -> Self { … }       // shift one rank toward the opponent
    pub fn fill_forward(self, c: Color) -> Self { … }  // pawn front span
    pub fn adjacent_files(self) -> Self { … }
    pub(crate) fn from_bits(bits: u64) -> Self { Self(bits) }
    pub(crate) fn bits(self) -> u64 { self.0 }
}
```

## 6. Layer 1 — Board Representation (private, beast-core)

The only part of the system that works with bitboards directly. All of its modules have `pub(crate)` visibility, so they are inaccessible outside `beast-core`.

| Module | Purpose | Visibility |
| --- | --- | --- |
| `bitboard` | the `Bitboard(u64)` type, shifts, `pop_lsb`, file and diagonal masks | `pub(crate)` |
| `attacks` | knight, king, and pawn attacks; magic tables for bishops and rooks | `pub(crate)` |
| `attacks::reference` | slow but obviously correct attack generation by walking rays | `#[cfg(test)]` and the `reference` feature only |
| `zobrist` | keys for pieces, castling rights, en passant, and side to move | `pub(crate)` |
| `board_state` | the `by_kind[6]` and `by_color[2]` arrays and the `[Option<Piece>; 64]` mailbox | `pub(crate)` |

**Magic bitboards.** Magic bitboards are the primary implementation of bishop and rook attacks ([ADR 0004](decisions/0004-magic-bitboards-over-pext.md)).

**Build-time table generation.** Magic numbers and Zobrist keys are produced by `build.rs` with a fixed seed and written to `OUT_DIR`. Since the tables never change at runtime, they do not violate the explicit-state principle. Generated code is excluded from coverage metrics; the generation logic itself lives in a separate module included both in `build.rs` and in the tests, so it is tested like ordinary code.

## 7. Layer 2 — Position API (beast-core)

`Position` is the single public entry point to the rules of chess. Through it you can find out what is on the board, which moves are currently legal, and how the position changes after a move. All answers are returned as layer 0 types.

```rust
// beast_core::position — public API
pub struct Position { /* board_state, history: Vec<StateInfo>, ... — all private */ }

impl Position {
    // Construction and serialization
    pub fn startpos() -> Self;
    pub fn from_fen(fen: &str) -> Result<Self, FenError>;
    pub fn to_fen(&self) -> String;
    pub fn parse_uci_move(&self, s: &str) -> Result<Move, MoveParseError>;
    pub fn parse_san(&self, s: &str) -> Result<Move, MoveParseError>;   // PGN parsing in beast-arena

    // State queries
    pub fn side_to_move(&self) -> Color;
    pub fn piece_on(&self, sq: Square) -> Option<Piece>;
    pub fn pieces(&self, c: Color, k: PieceKind) -> SquareSet;
    pub fn occupied_by(&self, c: Color) -> SquareSet;
    pub fn king_square(&self, c: Color) -> Square;
    pub fn castling_rights(&self) -> CastlingRights;
    pub fn key(&self) -> u64;                  // Zobrist, for the TT and repetition detection only

    // Attacks (semantic, no bitboards)
    pub fn attacks_from(&self, sq: Square) -> SquareSet;
    pub fn attackers_to(&self, sq: Square, by: Color) -> SquareSet;
    pub fn checkers(&self) -> SquareSet;
    pub fn pinned(&self, c: Color) -> SquareSet;
    pub fn in_check(&self) -> bool;

    // Moves
    pub fn generate<G: GenKind>(&self, out: &mut MoveList);  // Captures | Quiets | Evasions | All
    pub fn is_legal(&self, mv: Move) -> bool;  // validates a move from the TT or killer table
    pub fn gives_check(&self, mv: Move) -> bool;
    pub fn is_capture(&self, mv: Move) -> bool;
    pub fn captured_piece(&self, mv: Move) -> Option<PieceKind>;
    pub fn see_ge(&self, mv: Move, threshold: i32) -> bool;

    // State changes
    pub fn make_move(&mut self, mv: Move);
    pub fn unmake_move(&mut self);
    pub fn make_null(&mut self);
    pub fn unmake_null(&mut self);

    // Draw rules
    pub fn is_repetition(&self, plies_from_root: Ply) -> bool;
    pub fn halfmove_clock(&self) -> u16;
    pub fn has_insufficient_material(&self) -> bool;

    // For tests and evaluation
    pub fn mirrored(&self) -> Self;            // mirror with colors swapped
    pub fn game_phase(&self) -> Phase;
}
```

**Decisions**

- The Zobrist key is exposed as an opaque `u64` ([ADR 0002](decisions/0002-square-set-and-opaque-zobrist-key.md)).
- Moves are undone with `make_move` / `unmake_move` and an internal `StateInfo` stack ([ADR 0005](decisions/0005-make-unmake-with-state-stack.md)).
- The generator returns only legal moves, split by category: `generate::<Captures>`, `<Quiets>`, `<Evasions>` ([ADR 0006](decisions/0006-legal-move-generation-by-category.md)).
- SEE is implemented in layer 2 as `see_ge` ([ADR 0007](decisions/0007-see-in-beast-core.md)).

**Position invariants** (enforced by tests and `debug_assert!`):

- `make_move(m)` followed by `unmake_move()` restores the original position bit for bit, including the key.
- The incrementally updated key returned by `key()` matches the key computed from scratch.
- The bitboards and the mailbox describe the same placement of pieces.
- The side not to move is never in check.
- For any reachable position, `from_fen(to_fen(p)) == p`.

## 8. Layer 3 — Position Evaluation (beast-eval)

Evaluation is implemented as a pure function that depends only on `&Position` and the `EvalParams` weight set. It accesses the position exclusively through the Position API and `SquareSet`, so each term in the code reads like a chess rule rather than a sequence of bit operations.

```rust
// beast_eval — public API
pub trait Evaluator {
    /// Score from the perspective of the side to move.
    fn evaluate(&mut self, pos: &Position) -> Score;
}

pub struct ClassicalEval { params: EvalParams }

impl ClassicalEval {
    pub fn new(params: EvalParams) -> Self;
    pub fn evaluate_traced(&self, pos: &Position) -> (Score, EvalTrace);
}

pub struct EvalParams {          // all weights are TaperedScore, serialized to TOML
    pub material: MaterialParams,
    pub psqt: PsqtParams,
    pub mobility: MobilityParams,
    pub pawns: PawnParams,
    pub king_safety: KingSafetyParams,
    pub initiative: InitiativeParams,
    pub tempo: TaperedScore,
}

pub struct EvalTrace { /* (Term, Color, TaperedScore) for each term */ }
```

**Evaluation terms**

| Term | What it accounts for | Role in the study |
| --- | --- | --- |
| Material | piece values and the bishop pair bonus | baseline |
| PSQT | piece-square tables for each piece type | baseline |
| Mobility | number of safe squares available to the pieces | baseline |
| Pawn structure | isolated, doubled, and passed pawns | baseline |
| King safety | strength of the attack on the king zone and the state of the pawn shield | baseline; weights vary with the profile |
| Initiative | development lead, open lines toward the enemy king, pawn storm, number of attacking pieces | new; enabled by the profile |
| Tempo | small bonus for the side to move | baseline |

**`EvalTrace` for testing.** The `evaluate_traced` method returns the contribution of each term separately. This underpins unit tests of individual terms, per-term symmetry checks, and possible future weight tuning via Texel tuning.

**Computed from scratch.** The evaluation is recomputed in full every time, with no incremental updates ([ADR 0008](decisions/0008-evaluation-from-scratch.md)).

**Evaluation is style-neutral.** The initiative terms are no different from the rest: they are ordinary components with their own weights. How a style profile is turned into weights is described in Section 10 ([ADR 0009](decisions/0009-style-as-data.md)).

## 9. Layer 4 — Search (beast-search)

Search is implemented as a generic algorithm that knows nothing about bitboards, the concrete evaluation function, or the selected style. It works with `Position`, the `Evaluator` trait, and the `SearchPolicy` trait; through the latter, style influences pruning and reduction decisions as well as the draw score.

```rust
// beast_search — public API
pub struct Searcher<E: Evaluator, P: SearchPolicy> { /* tt, history, killers, eval, policy */ }

impl<E: Evaluator, P: SearchPolicy> Searcher<E, P> {
    pub fn new(eval: E, policy: P, tt_size_mb: usize) -> Self;
    pub fn search(&mut self, pos: &mut Position, limits: &Limits,
                  stop: &AtomicBool, obs: &mut dyn SearchObserver) -> SearchResult;
    pub fn clear(&mut self);                  // ucinewgame
}

pub struct Limits { pub depth: Option<Depth>, pub nodes: Option<u64>,
                    pub move_time: Option<Duration> }

pub struct SearchResult { pub best: Move, pub ponder: Option<Move>,
                          pub score: Score, pub depth: Depth, pub nodes: u64, pub pv: Vec<Move> }

pub trait SearchObserver {                     // UCI prints info, beast-arena collects metrics
    fn on_iteration(&mut self, info: &IterationInfo);
}
```

**Search structure**

| Module | What it does |
| --- | --- |
| `driver` | manages iterative deepening and monitors the limits and the `stop` flag |
| `pvs` | negamax with PVS, null-move pruning, futility pruning, LMR, plus repetition and fifty-move rule checks |
| `qsearch` | quiescence search: considers captures and check evasions, prunes moves by SEE |
| `tt` | transposition table with compressed entries, depth-preferred replacement, and ply-adjusted mate scores |
| `ordering` | `MovePicker` yields moves in this order: TT move → good captures (MVV-LVA, SEE ≥ 0) → killer moves → quiet moves by history → bad captures |
| `tables` | history and killer tables |

**SearchPolicy: the extension point for style heuristics**

Wherever the search decides whether to prune or reduce a branch, it consults the policy. The search computes the facts about a move itself and passes them ready-made, so the policy never has to analyze the position on its own.

```rust
pub struct MoveFacts {
    pub is_capture: bool,
    pub gives_check: bool,
    pub see_non_negative: bool,
    pub hits_king_zone: bool,        // the move attacks the opponent's king zone
}

pub trait SearchPolicy {
    fn qsearch_see_threshold(&self, f: &MoveFacts) -> i32 { 0 }
    fn allow_futility(&self, f: &MoveFacts, depth: Depth) -> bool { true }
    fn lmr_adjustment(&self, f: &MoveFacts, depth: Depth) -> i32 { 0 }
    fn draw_score(&self, us: Color) -> Score { Score::DRAW }   // contempt
}

pub struct ClassicalPolicy;                    // all methods use their defaults
impl SearchPolicy for ClassicalPolicy {}
```

The default implementations correspond to the classical engine, so `ClassicalPolicy` contains no code at all. Computing `MoveFacts` costs almost nothing: the search computes `is_capture`, `gives_check`, and SEE anyway, and `hits_king_zone` is the intersection of the piece's attacks from the destination square with the enemy king zone, that is, a few `SquareSet` operations.

**Search knows only the trait.** `beast-search` depends on `beast-eval` without the `classical` feature, so it sees only the `Evaluator` trait ([ADR 0003](decisions/0003-static-dispatch-search-knows-only-traits.md)).

## 10. Layer 5 — Strategy: Style and Aggression (beast-style)

Style logic is concentrated in a dedicated `beast-style` crate that sits above evaluation and search. It turns a profile into two outputs: a weight set for `ClassicalEval` and a `SearchPolicy` implementation. Neither evaluation nor search has any notion of what "aggression" is.

```rust
// beast_style — public API
#[derive(Clone, Serialize, Deserialize)]
pub struct StyleProfile {
    pub initiative_weight: f32,        // multiplier for initiative terms, 0.0 = disabled
    pub king_attack_scale: f32,        // multiplier for the attack on the enemy king, 1.0 = baseline
    pub sacrifice_see_margin: i32,     // allowed negative SEE for moves into the king zone, cp
    pub king_threat_lmr_relief: i32,   // how much less to reduce such moves
    pub king_threat_no_futility: bool, // do not futility-prune such moves
    pub contempt: i32,                 // draw penalty, cp
}

impl StyleProfile {
    pub const NEUTRAL: Self;           // identical to the classical engine
    pub const MAX: Self;               // upper bound of aggression
    pub fn at_level(level: f32) -> Self;            // NEUTRAL → MAX: numbers linearly, booleans from level 0.5
    pub fn only(component: Component, level: f32) -> Self;  // for ablation
    pub fn eval_params(&self, base: &EvalParams) -> EvalParams;
}

pub struct StylePolicy { profile: StyleProfile }
impl SearchPolicy for StylePolicy { /* reads MoveFacts and the profile */ }
```

**How each parameter affects the engine**

| Parameter | Where it acts | How |
| --- | --- | --- |
| `initiative_weight` | evaluation | scales the `InitiativeParams` weights |
| `king_attack_scale` | evaluation | scales the attack weights in `KingSafetyParams` without affecting the engine's own defense |
| `sacrifice_see_margin` | search | for moves with `hits_king_zone`, the threshold in `qsearch_see_threshold` and in SEE pruning drops to `-margin` |
| `king_threat_lmr_relief` | search | `lmr_adjustment` eases reductions for moves that threaten the king |
| `king_threat_no_futility` | search | `allow_futility` returns `false` for such moves |
| `contempt` | search | `draw_score` returns `-contempt` for the engine's own side |

**One axis for the main experiments, individual parameters for ablation.** The main matches are played at aggression levels `at_level(0.0, 0.25, 0.5, 0.75, 1.0)`. In ablation matches, components are enabled one at a time via `only(...)` to assess the contribution of each.

**The key implementation requirement.** `StylePolicy` with the `NEUTRAL` profile must behave exactly like `ClassicalPolicy`: on a set of node-limited positions it must choose the same move, report the same score, and visit the same number of nodes. This differential test guarantees that all differences observed in the experiments are caused by the profile itself.

Concrete `MAX` values are not yet defined; they will be tuned with short matches.

## 11. Layer 6 — Engine and Protocol (beast-engine, beast-uci)

`beast-engine` serves as the composition root: this is the only place where it is decided which implementations work together — `ClassicalEval`, `StylePolicy`, the time manager, and, if it is implemented, the opening book. UCI support is provided by the `beast-uci` crate: its library part contains the command parser, while the binary only translates text commands into `beast-engine` calls and depends on nothing else.

```rust
// beast_engine — public API
pub struct Engine { /* position, searcher, book, options, search thread */ }

impl Engine {
    pub fn new(cfg: EngineConfig) -> Self;
    pub fn set_option(&mut self, name: &str, value: &str) -> Result<(), OptionError>;
    pub fn new_game(&mut self);
    pub fn set_position(&mut self, fen: Option<&str>, moves: &[&str]) -> Result<(), PositionError>;
    pub fn go(&mut self, req: GoRequest, obs: Box<dyn SearchObserver + Send>) -> SearchHandle;
    pub fn stop(&self);
}

pub struct EngineConfig { pub style: StyleProfile, pub book: BookMode,
                          pub time: TimePolicy, pub hash_mb: usize }

pub enum TimePolicy { FixedPerMove(Duration), Nodes(u64), Depth(Depth) }
```

**Modules**

| Module | Purpose |
| --- | --- |
| `beast_engine::time` | converts `GoRequest` and `TimePolicy` into `Limits`. By default each move gets a fixed time budget (tens of milliseconds) regardless of the game clock; the `Nodes` mode is intended for deterministic tests |
| `beast_engine::book` | nice to have (Section 2): a built-in opening book with the Scotch Game or the Ruy Lopez as White, and the Najdorf against 1.e4 and the Grünfeld against 1.d4 as Black. Book lookup uses `Position::key()`; disabled via the `OwnBook` option |
| `beast_engine::options` | UCI options `Hash`, `OwnBook`, `Aggression` (a level from 0 to 100, mapped to the aggression coefficient from 0 to 1), `StyleFile` (path to a TOML profile), and `NodesPerMove` |
| `beast_uci::parser` | parses protocol lines into `Command`; a pure function that serves as a fuzzing target |
| `beast_uci::session` | reads stdin, calls `Engine` methods, prints `info` and `bestmove` |

**The book is not used in experiments.** Matches start from a set of balanced positions (Section 12; [ADR 0012](decisions/0012-experiment-methodology.md)).

**Search runs on a separate thread.** The `go` method starts the search on a background thread and returns a `SearchHandle`, while `stop` sets an `AtomicBool`. The search itself remains single-threaded, so reproducibility is preserved.

## 12. Experimental Infrastructure (beast-arena)

The `beast-arena` binary crate turns the research questions into runs that can be repeated at any time. It generates configurations, runs matches via `fastchess`, processes PGN files, and computes Elo and style metrics. `beast-arena` depends on `beast-engine` and the public API of `beast-core`, so the metrics are computed under the same rules the engine plays by.

**Stages of an experiment**

1. `beast-arena plan` reads an experiment description from TOML and produces engine configurations: `StyleProfile` profiles, limits, and seeds.
2. `beast-arena run` runs `fastchess` on a set of balanced starting positions; each position is played twice, with the engines swapping colors.
3. `beast-arena metrics` replays the PGN through `Position`, computes style metrics, and saves them to CSV.
4. `beast-arena stats` computes Elo with a 95% confidence interval using the pentanomial model and produces charts for the report ([ADR 0012](decisions/0012-experiment-methodology.md)).

**Style metrics** (defined formally so that they can be verified by tests)

| Metric | How it is computed |
| --- | --- |
| Sacrifice rate | share of the engine's moves for which `see_ge(mv, -100) == false`, i.e., moves that, according to static exchange evaluation, lose more than a pawn (approximation: only the exchange on the destination square is considered) |
| King pressure | average number of own pieces attacking the enemy king zone after the engine's move |
| Decisiveness | share of games that ended in a win or a loss |
| Game length | average number of plies until the end of the game |

**Experiment plan**

| Experiment | Question | Configurations | Opponent | Games per configuration |
| --- | --- | --- | --- | --- |
| E1 — aggression scale | RQ1, RQ2 | levels 0.25, 0.5, 0.75, and 1.0 | the same engine at level 0 | 2000 |
| E2 — ablation | RQ1, RQ2 | each of the 6 parameters individually, level 1.0 | the same engine at level 0 | 1000 |
| E3 — opponent strength | RQ3 | levels 0 and 1.0 | Stockfish with `UCI_Elo` at three levels | 1000 |

In total this is about 20,000 games. At \~50 ms per move with 8 matches running in parallel, this takes roughly 3–5 hours of machine time, i.e., a single overnight run. The `UCI_Elo` levels for E3 will be chosen after the strength of the baseline engine has been measured, so that the opponents are close to it in strength. Stockfish's nominal levels are calibrated for longer time controls, so the actual strength of each level at 50 ms per move is measured with separate matches rather than taken at face value.

**Strength regression control.** Every search change that affects play is validated by an SPRT match against the previous version with hypotheses \[0, 5\] Elo, and refactorings without functional changes by matching the bench fingerprint (Section 13; [ADR 0012](decisions/0012-experiment-methodology.md)).

## 13. Testing by Layer

Layer boundaries are also natural testing points: everything above a boundary is tested through the public API, and everything below it has its own reference to compare against. The coverage target (at least 90%) applies to `beast-core`, `beast-eval`, `beast-search`, and `beast-style`. The mutation testing target (at least 85% of mutants killed) applies to `beast-core` and `beast-eval`. Search and style produce many equivalent mutants: changing an LMR constant does not break any correctness test. For these crates, the share of killed mutants is therefore measured and analyzed in the report without a hard threshold.

| Layer | Approach | What is verified |
| --- | --- | --- |
| 0 — types | unit tests, proptest | lossless `Move` encoding and decoding; algebraic properties of `SquareSet` (associativity, De Morgan's laws, `len` matching the number of elements yielded by `iter`) |
| 1 — board | differential testing | magic attacks match the reference ray-walking generator on random placements (proptest) |
| 2 — Position | perft | node counts on reference positions (the starting position, Kiwipete, and positions 3–6 from the Chess Programming Wiki) up to depth 5 on every CI run; deeper runs (depth 6) are a separate release-mode job |
| 2 — Position | differential testing | the set of legal moves matches the `shakmaty` crate (dev-dependency) over random games |
| 2 — Position | proptest | make/unmake restores the original position; the incremental key equals the key computed from scratch; FEN survives a round trip |
| 2 — Position | fuzzing (`cargo-fuzz`) | `from_fen`, `parse_uci_move`, and `parse_san` never panic on any input |
| 3 — evaluation | proptest | `evaluate(p) == evaluate(p.mirrored())` (the score from the side to move's perspective is unchanged by mirroring with colors swapped), separately for each term from `EvalTrace` |
| 3 — evaluation | term unit tests | expected signs and relationships on hand-picked positions |
| 4 — search | test position suites | mates in 1–3 and tactical positions with a known best move |
| 4 — search | test trait implementations | a material-only `Evaluator`; a `SearchPolicy` that records calls to verify that the policy is consulted at the right points |
| 4 — search | regression bench | a fixed set of node-limited positions; the total node count serves as the version's "fingerprint" |
| 5 — style | differential testing | `StylePolicy(NEUTRAL)` ≡ `ClassicalPolicy`: the same move, score, and node count |
| 6 — UCI | fuzzing and scenario tests | the command parser never panics; recorded node-limited sessions produce the expected output (time and speed fields are not compared) |
| all | architecture test | the actual dependency graph between crates matches the allowed one (Section 3) |

**Bug-lab.** The `buglab/` directory contains at least 25 patches, each introducing a single logic error: an incorrect en passant capture, castling rights not revoked after a rook is captured, a wrong pin mask, a missed Zobrist update, and so on. A script applies the patches one at a time to a clean copy of the code and runs the tests; each patch must cause at least one test to fail. A mapping table "defect → test that caught it" will be included in the report. The patches are tied to a specific commit; if a patch no longer applies after code changes, it is updated together with those changes.

**How bug-lab differs from cargo-mutants.** Mutation testing shows whether the tests react to mechanical changes in the code. Bug-lab checks whether the tests catch precisely the kinds of bugs that typically occur when developing chess engines. Together, these two metrics give a fuller picture of test quality.

## 14. Changes after approval

- `Ply` is limited to `0..=255`, so every `Score` fits in an `i16` ([ADR 0013](decisions/0013-ply-bound-and-score-representation.md)).
- A position is valid when it satisfies the rules of [ADR 0018](decisions/0018-valid-position-rules.md): one king per side, no pawn on the first or eighth rank, at most eight pawns and extra pieces per side, the side not to move not in check, castling rights and the en passant square consistent with the board. `from_fen` and the invariant check apply the same rules.
- `from_fen` accepts exactly the FEN that `to_fen` prints, and both move counters saturate at 65535, so `from_fen(to_fen(p)) == p` holds for every position; the UCI layer repairs nonstandard FENs from GUIs before calling `from_fen` ([ADR 0019](decisions/0019-canonical-fen-and-saturating-counters.md)).
- A wrong pair of make and unmake, a move that does not start on a piece of the side to move, and a null move in check panic in every build, not only through `debug_assert!`; a null move changes neither move counter ([ADR 0021](decisions/0021-undo-record-and-misuse-checks.md)).
- The Position API gains `is_capture_stage(&self, mv: Move) -> bool`, true exactly for the moves of `generate::<Captures>` ([ADR 0023](decisions/0023-captures-category-and-capture-stage.md)).
- `key()` returns the `Key` newtype instead of `u64` ([ADR 0024](decisions/0024-zobrist-key-newtype.md)).
- The engine follows the FIDE Laws of Chess in force from 1 January 2023, the PGN standard of 12 March 1994, and the UCI description of April 2006 ([ADR 0027](decisions/0027-reference-standards.md)).
- The fuzz targets in `fuzz/` build with a nightly compiler of a fixed date, while the workspace stays on stable; the short run in CI uses a fixed seed and a fixed number of runs ([ADR 0028](decisions/0028-fuzzing-toolchain-and-short-run.md)).
- Coverage is measured with `cargo-llvm-cov` on the stable compiler ([ADR 0029](decisions/0029-coverage-with-cargo-llvm-cov.md)).
- The Position API gains `king_zone(&self, c: Color) -> SquareSet`: the king square and every square the king attacks, the one zone that evaluation, search and arena use ([ADR 0030](decisions/0030-king-zone-in-the-position-api.md)).
- `EvalParams` is read and written with `serde` and `toml` in `beast-eval` only; a `TaperedScore` is written as `[mg, eg]`, unknown and missing keys are errors, and the default weights live in `crates/beast-eval/params/default.toml` ([ADR 0031](decisions/0031-toml-form-of-eval-params.md)).
- The initial piece values and piece-square tables are PeSTO's; the weights of the other terms start as small values chosen by hand ([ADR 0032](decisions/0032-source-of-the-initial-weights.md)).
- Each evaluation term of section 8 has an exact definition in terms of the Position API ([ADR 0033](decisions/0033-definitions-of-the-evaluation-terms.md)).
- The proptest configuration and a generator of random positions are shared by every crate through the `test-support` feature of `beast-core` ([ADR 0034](decisions/0034-property-test-support-for-every-crate.md)).
- `SearchResult::best` is `Option<Move>`, `None` at a root without legal moves; a node is every position the search reaches, the node limit is exact, and the result is that of the last completed iteration, with depth 1 always completed ([ADR 0035](decisions/0035-search-limits-nodes-and-result.md)).
- The transposition table has one 12-byte entry per slot with a 32-bit key check and a generation, and its moves are checked with `is_legal` before use ([ADR 0036](decisions/0036-transposition-table-entries-and-replacement.md)).
- `MovePicker` stages, killer moves and history updates have exact rules ([ADR 0037](decisions/0037-move-ordering-killers-and-history.md)).
- Draws are detected at every node of the main search but the root; `draw_score(us)` takes the side to move at the root and is negated for the other side; the quiescence search uses neither the transposition table nor draw detection ([ADR 0038](decisions/0038-draws-draw-score-and-quiescence.md)).
- The Position API gains `attacks_after(&self, mv: Move) -> SquareSet`, the attacks of the moved piece after the move, for `MoveFacts::hits_king_zone` ([ADR 0039](decisions/0039-attacks-after-a-move-in-the-position-api.md)).
- The regression bench is an example of `beast-search` with `beast-eval` as a dev-dependency, run by `cargo xtask bench` ([ADR 0040](decisions/0040-regression-bench-as-an-example.md)).
- `Score` gains `get(self) -> i32` and `from_raw(value: i32) -> Option<Score>` for values within ±32 000, which the search uses for null windows and the transposition table ([ADR 0041](decisions/0041-raw-value-of-a-score.md)).
- The regression bench searches each position to a fixed depth of 6 instead of 50 000 nodes, since an exact node limit makes the total the same for every version ([ADR 0042](decisions/0042-bench-at-a-fixed-depth.md)).
- `EngineConfig` has only `time` and `hash_mb` until `beast-style` and the book add `style` and `book`; after a `position` that fails the engine has no position, and `go` answers `bestmove 0000` ([ADR 0043](decisions/0043-engine-of-the-mvp.md)).
- The default `TimePolicy` is `FixedPerMove(50 ms)`, capped at a twentieth of the own clock; limits named by `go` take precedence over the policy, `Ponder` is not offered and `searchmoves` is ignored ([ADR 0044](decisions/0044-time-policy-and-go-limits.md)).
- The UCI parser skips unknown words, the UCI layer repairs only FENs without counters or with fullmove 0, `0000` in `position` is an error, and the session answers `isready` during a search ([ADR 0045](decisions/0045-uci-parser-and-session.md)).
- Recorded sessions are text files of `>` and `<` lines, run in process, waiting for `bestmove` after each `go`, compared without `time` and `nps` ([ADR 0046](decisions/0046-recorded-session-tests.md)).
- `cargo xtask match` plays 20 self-play games with fastchess v1.8.3-alpha from `FASTCHESS` and judges them by replaying the PGN with `shakmaty` ([ADR 0047](decisions/0047-self-play-match-with-fastchess.md)).
- `cargo xtask sprt <base-ref>` tests the working copy against `<base-ref>` with fastchess at `tc=8+0.08`, `-sprt elo0=0 elo1=5 alpha=0.05 beta=0.05 model=logistic`, at most 20 000 games, judging every game by the replay of ADR 0047; a heuristic whose test accepts H0 is not committed ([ADR 0048](decisions/0048-sprt-against-the-previous-version.md)).
- SPRT starts from 1000 positions of `xtask/data/sprt.epd`, generated once by `cargo xtask openings` from 8 random half-moves of a fixed seed and kept when the engine scores them within ±50 centipawns at depth 8 ([ADR 0049](decisions/0049-balanced-positions-for-sprt.md)).
- The expected bench fingerprint is kept in `crates/beast-search/bench.txt`, which `cargo xtask bench` compares, and a commit that changes play names the new total as `Bench: <total>` ([ADR 0050](decisions/0050-bench-fingerprint-in-a-file.md)).
- `SearchPolicy` gains `allow_null_move`, `allow_futility` and `lmr_adjustment` (added to the reduction), each with its heuristic; the SEE pruning of the quiescence search, there since ADR 0038, gets no SPRT of its own ([ADR 0051](decisions/0051-policy-hooks-for-pruning.md)).
- Null-move pruning applies at non-PV nodes not in check, after no null move, with a piece other than pawns, at depth 3 or more, a beta that is no mate score and a static evaluation at least beta, with R = 3 + depth / 4 and no verification ([ADR 0052](decisions/0052-null-move-pruning.md)).
- Futility pruning skips quiet moves that give no check, other than the first, at non-PV nodes of depth 1 to 3 not in check, when the static evaluation plus 150, 300 or 450 centipawns is at most alpha ([ADR 0053](decisions/0053-futility-pruning.md)).
- Late move reductions reduce quiet moves without check from the quiet stage at depth 3 or more by ⌊0.75 + ln d · ln i / 2.25⌋, one less at PV nodes, plus the adjustment of the policy, bounded to [0, d − 2], with a full-depth search again above alpha ([ADR 0054](decisions/0054-late-move-reductions.md)).
- The initiative terms count, for each side, its knights and bishops off their start squares, the files at and next to the enemy king without its own pawn, its pawns on those files on ranks 4 to 6, and its pieces that attack the enemy king zone, by count; every weight is 0 by default ([ADR 0055](decisions/0055-initiative-terms.md)).
- `initiative_weight` scales reference initiative weights kept in `crates/beast-style/params/initiative.toml`, which `eval_params` writes into the weights, so the default weights stay those of the classical engine ([ADR 0056](decisions/0056-reference-initiative-weights.md)).
- `king_attack_scale` scales `KingSafetyParams::own_attack`, the attack weights of the side that `ClassicalEval::set_own_side` names, which the engine sets to the root side through `Searcher::eval_mut`; the attack on its own king and the pawn shield keep their weights ([ADR 0057](decisions/0057-own-king-attack-weights.md)).
- A style profile is a TOML table of the six parameters, checked like the weights; `MAX` is 1.0, 2.0, 200, 2, true and 50 until calibrated, `at_level` bounds the level to [0, 1] and rounds integers to the nearest, and `only` keeps `NEUTRAL` for the other parameters ([ADR 0058](decisions/0058-style-profile-format-and-levels.md)).
- The engine options `Aggression` (0 to 100, `at_level(value / 100)`) and `StyleFile` (a profile file) set the style, the last one set deciding; a new profile clears the tables ([ADR 0059](decisions/0059-style-options-of-the-engine.md)).
- `beast-arena` depends on `beast-core` and `beast-engine`, which re-exports `StyleProfile` and `Component`; its stages `plan`, `run`, `metrics` and `stats` hand their files to each other in `target/arena/<name>/`, `run` takes fastchess from `FASTCHESS`, and `cargo xtask experiment <file>` builds the engine and runs the four stages ([ADR 0060](decisions/0060-arena-crate-and-one-command.md)).
- An experiment is a TOML file in `crates/beast-arena/experiments/`; every configuration plays every opponent from the first `games / 2` positions of `xtask/data/sprt.epd`, each twice with the colors swapped, at `st=0.05` with a margin of 100 ms, the profiles passed as `StyleFile`, and Stockfish with `UCI_LimitStrength=true` at temporary `UCI_Elo` levels of 1320, 1600 and 2000 until they are measured ([ADR 0061](decisions/0061-experiment-format-and-plan.md)).
- The metrics count the moves of the configuration from the FEN of a game replayed with `Position::parse_san`; the king pressure counts its knights, bishops, rooks and queens that attack the enemy king zone, and `metrics` writes `games.csv` per game and `metrics.csv` per match ([ADR 0062](decisions/0062-style-metrics-and-csv.md)).
- `stats` pairs games by the `Round` tag and leaves out incomplete pairs, computes the score interval `μ ± 1.96 · σ / √N` of the pentanomial model and its logistic Elo, gives the metrics intervals over games, and draws the charts as SVG of its own ([ADR 0063](decisions/0063-pentanomial-statistics-and-charts.md)).
- `stats` draws every chart with a title and subtitle, rows grouped by opponent and labeled by configuration, Elo bars colored by sign and a value column, in a light and a dark theme, and writes `report.html`, a self-contained page of the plan, the charts and a table with an Auto, Light and Dark switch ([ADR 0064](decisions/0064-styled-charts-and-html-report.md)).
- A configuration of an experiment can give its profile as a table of the six keys instead of a level, read as strictly as a `StyleFile`, for the calibration of `MAX` beyond the temporary one ([ADR 0065](decisions/0065-explicit-profiles-in-experiments.md)).
- `MAX` is the temporary profile of ADR 0058, 1.0, 2.0, 200, 2, true and 50, kept by short matches of its multiples 0.5, 1, 1.5 and 2 against level 0 as the largest whose Elo is not below −100, −80.4 ([ADR 0066](decisions/0066-calibration-of-the-max-profile.md)).
- E3 plays Stockfish at `UCI_Elo` 2100, 2500 and 2650 in place of the temporary levels, those measured at 50 ms per move nearest to +200, 0 and −200 Elo from level 0 ([ADR 0067](decisions/0067-stockfish-levels-of-e3.md)).
- The results come from E1 to E3 at a quarter of their games, 500, 250 and 250 per match, in `e1-quick.toml`, `e2-quick.toml` and `e3-quick.toml`, while the full files keep the games of section 12; the answers are in [results.md](results.md) ([ADR 0068](decisions/0068-quarter-scale-runs-of-e1-to-e3.md)).
- `cargo xtask coverage` requires 90% of the lines of each of `beast-core`, `beast-eval`, `beast-search` and `beast-style`, without `build.rs` and its generated code, in CI; `cargo xtask buglab` applies each patch of `buglab/` to a clean worktree and requires a failing test of the crate it changes ([ADR 0069](decisions/0069-coverage-threshold-and-bug-lab.md)).
- `cargo xtask mutants` runs `cargo-mutants` on the four crates, requires 85% of the viable mutants of `beast-core` and `beast-eval` killed, caught or timed out, reports `beast-search` and `beast-style`, and every survivor is classified in the results ([ADR 0070](decisions/0070-mutation-testing.md)).
