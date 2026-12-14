# beast-rs

beast-rs is a UCI chess engine written in Rust with an adjustable playing style. A single aggression coefficient in [0, 1] drives six evaluation and search parameters: at 0 the engine plays a calm, material-first game, and as the coefficient rises to 1 it shifts toward initiative and attacks on the king. The engine is built as a reproducible experiment on how aggression changes playing strength and style: it is designed to be single-threaded, deterministic in node-limited mode, and covered by perft, differential, property-based, and fuzz tests.

## Running the engine

Build the engine, the binary `beast-uci`, in release mode:

```bash
cargo build --release --locked --package beast-uci
```

The binary is `target/release/beast-uci` (`beast-uci.exe` on Windows). It speaks UCI on stdin and
stdout, so any UCI GUI can play it, Cute Chess, Arena or BanksiaGUI among them: add it in the
GUI's list of engines as a UCI engine with this file as the command, and no arguments. It has four
options: `Hash`, the transposition table in megabytes (1 to 1024, default 16);
`NodesPerMove`, which searches every move to that many nodes when it is above 0, the
deterministic mode; `Aggression`, the playing style from 0, the classical engine, to 100, the most
aggressive; and `StyleFile`, the path of a TOML style profile with the six parameters of
`StyleProfile`, which replaces the level until it is set empty again; the option set last decides
([ADR 0059](docs/en/decisions/0059-style-options-of-the-engine.md)). With neither the clock nor a limit in `go`, it spends 50 ms on a move, and
never more than a twentieth of the time it has left
([ADR 0044](docs/en/decisions/0044-time-policy-and-go-limits.md)).

It can also be driven by hand; the engine answers each line as it arrives:

```text
uci
position startpos moves e2e4
go movetime 1000
quit
```

`cargo xtask match` plays the engine against itself under the tournament manager fastchess
(see the table below). Fastchess builds from source with `make` and a C++17 compiler (GCC 7.3 or Clang 8 and later);
the binary is `fastchess` in the root of its checkout:

```bash
git clone --depth 1 --branch v1.8.3-alpha https://github.com/Disservin/fastchess
make -C fastchess -j
FASTCHESS=$PWD/fastchess/fastchess cargo xtask match
```

On Windows fastchess does not build with the MSVC toolchain, since its tablebase code assumes a
64-bit `long`. Build it inside WSL with the commands above instead, and set `FASTCHESS` to a batch
file that runs it there in the current directory; fastchess then starts `beast-uci.exe` through
WSL:

```bat
@echo off
wsl --cd "%CD%" -- /home/<user>/fastchess/fastchess %*
```

## Running an experiment

The experiments of section 12 of the design doc are TOML files in
[`crates/beast-arena/experiments/`](crates/beast-arena/experiments): `e1.toml`, the aggression
scale, `e2.toml`, the ablation of each parameter, and `e3.toml`, the games against Stockfish;
`max.toml` is the calibration of the most aggressive profile, and `stockfish.toml` and
`stockfish-fine.toml` measure the levels of Stockfish that `e3.toml` plays, and `e1-quick.toml`,
`e2-quick.toml` and `e3-quick.toml` are E1 to E3 at a quarter of their games, the runs behind
[docs/en/results.md](docs/en/results.md). One
command reproduces an experiment from the workspace root; it needs fastchess in `FASTCHESS`, as
above, and for `e3.toml` a Stockfish executable in `STOCKFISH`:

```bash
FASTCHESS=$PWD/fastchess/fastchess cargo xtask experiment crates/beast-arena/experiments/e1.toml
```

It builds the engine and the arena in release, writes the plan and the style profiles of every
configuration to `target/arena/e1/`, plays every match there, one PGN per match, replays every
game to count the style metrics into `games.csv`, a row per game, and `metrics.csv`, a row per
match, and computes the Elo of every match with its 95% interval under the pentanomial model and
the metrics with theirs into `stats.csv`, with a chart for each, `elo.svg`, `sacrifice_rate.svg`,
`king_pressure.svg`, `decisiveness.svg` and `length.svg`. `target/arena/e1/report.html` puts it all
on one page that opens in any browser without a network: the plan, the charts and a table of every
match, in a light or a dark theme chosen with its Auto, Light and Dark switch. Each stage
can also be run alone, as `target/release/beast-arena plan <file>`, `run <file>`,
`metrics <file>` or `stats <file>` (see
[ARCHITECTURE.md](ARCHITECTURE.md#experimental-arena)).

## Development

Requires [rustup](https://rustup.rs); the toolchain pinned in `rust-toolchain.toml`, with the
`rustfmt`, `clippy` and `llvm-tools` components, is installed automatically on the first `cargo`
command.

| Command | What it does |
| --- | --- |
| `cargo xtask verify` | every project check: formatting (of `fuzz/` too), clippy with warnings denied (also on `beast-eval` without its default features), `cargo check -p beast-search` on its own (ADR 0003), tests, the tests of `beast-core` in a release build (where `debug_assert!` is off), rustdoc with warnings denied, `arch`, `docs` |
| `cargo xtask arch` | compares workspace crates, their dependencies and types with [ARCHITECTURE.md](ARCHITECTURE.md) |
| `cargo xtask docs` | checks that `docs/ua/` and `docs/en/` mirror each other (same files; same headings per level, tables and code blocks) and that relative links in Markdown files resolve |
| `cargo xtask proptest-random` | runs the tests of the workspace with a new proptest seed and prints it first; `PROPTEST_RNG_SEED=<seed> cargo test --workspace` repeats a failure ([ADR 0026](docs/en/decisions/0026-property-test-seeds-and-found-cases.md), [ADR 0034](docs/en/decisions/0034-property-test-support-for-every-crate.md)) |
| `cargo xtask openings` | regenerates `xtask/data/sprt.epd`, the 1000 balanced positions of the SPRT tests: 8 random legal half-moves from the start position with a fixed seed, kept when `beast-uci` scores the position within ±50 centipawns at depth 8, one engine per logical CPU; the same engine always gives the same file. The file is generated once and committed ([ADR 0049](docs/en/decisions/0049-balanced-positions-for-sprt.md)) |
| `cargo xtask perft-deep` | runs the depth 6 perft tests of `beast-core` in release mode; they are too slow for the debug build of the ordinary test run, which skips them |
| `cargo xtask bench` | runs the regression bench of `beast-search` in release: 12 positions searched to depth 6 with the classical evaluation, the tables cleared before each; it prints the nodes, best move and score of each and then `bench: <total> nodes`, the fingerprint of the search, the same on every machine, and fails unless the total is the one in `crates/beast-search/bench.txt` ([ADR 0050](docs/en/decisions/0050-bench-fingerprint-in-a-file.md), [ADR 0040](docs/en/decisions/0040-regression-bench-as-an-example.md), [ADR 0042](docs/en/decisions/0042-bench-at-a-fixed-depth.md)) |
| `cargo xtask match` | builds `beast-uci` in release and has fastchess play it against itself: 20 games at 8 s + 0.08 s a move, the ten openings of `xtask/data/openings.epd` each with both colors, two at a time, without adjudication, the PGN in `target/match/games.pgn`; then replays every game with `shakmaty` and fails on an illegal move, a game that does not end by checkmate, stalemate, insufficient material, the fifty-move rule or threefold repetition, or a result the final position does not give. Needs `FASTCHESS`, the path of a fastchess v1.8.3-alpha executable ([ADR 0047](docs/en/decisions/0047-self-play-match-with-fastchess.md)) |
| `cargo xtask sprt <base-ref> [--concurrency N]` | builds `beast-uci` from `<base-ref>` in a `git worktree` and from the working copy, and has fastchess play them from the positions of `xtask/data/sprt.epd` with both colors at 8 s + 0.08 s a move until its SPRT with H0 = 0 Elo and H1 = 5 Elo, logistic, α = β = 0.05, decides, at most 20 000 games, half the logical CPUs at a time by default; judges every game like `cargo xtask match`, writes the PGN and the results to `target/sprt/`, prints the line for the commit message, and exits with 0 only when H1 is accepted. Needs `FASTCHESS`; it takes hours, so CI does not run it ([ADR 0048](docs/en/decisions/0048-sprt-against-the-previous-version.md)) |
| `cargo xtask experiment <experiment.toml>` | builds `beast-uci` and `beast-arena` in release and runs the stages of the arena on the experiment from the workspace root: `plan`, which writes the plan and the profiles to `target/arena/<name>/`, `run`, which plays every match with fastchess, each position twice with the colors swapped, one PGN per match, `metrics`, which replays every game and writes the sacrifice rate, the king pressure, the decisiveness and the game length to `games.csv` and `metrics.csv`, and `stats`, which writes the Elo of every match with its 95% pentanomial interval and the metrics with theirs to `stats.csv`, draws them as SVG charts in a light and a dark theme, and writes `report.html`, one page with the plan, the charts and the table. Needs `FASTCHESS`, and `STOCKFISH` for Stockfish opponents; it takes hours, so CI does not run it ([ADR 0060](docs/en/decisions/0060-arena-crate-and-one-command.md), [ADR 0061](docs/en/decisions/0061-experiment-format-and-plan.md)) |
| `cargo xtask coverage` | runs the tests of `beast-core`, `beast-eval`, `beast-search` and `beast-style` once under `cargo-llvm-cov`, prints the line coverage of each file and of each crate, writes an HTML report to `target/llvm-cov/html/`, and fails when a crate covers less than 90% of its lines, without `build.rs` and the code it generates; CI runs it. Needs `cargo install cargo-llvm-cov --version 0.9.4 --locked` ([ADR 0029](docs/en/decisions/0029-coverage-with-cargo-llvm-cov.md), [ADR 0069](docs/en/decisions/0069-coverage-threshold-and-bug-lab.md)) |
| `cargo xtask buglab` | applies each patch of `buglab/`, a typical engine defect, in turn to a clean worktree of `HEAD` in `target/buglab/`, runs the tests of the crate it changes, prints the tests that caught it, and fails when a patch does not apply or no test fails ([ADR 0069](docs/en/decisions/0069-coverage-threshold-and-bug-lab.md)) |
| `cargo xtask mutants [crate…] [--jobs N]` | runs `cargo-mutants` on `beast-core`, `beast-eval`, `beast-search` and `beast-style`, or on the crates named, with six copies of the tree at once by default, writes the outcomes to `target/mutants/<crate>/mutants.out/`, prints the share of killed mutants, caught or timed out, among the viable ones, and fails when `beast-core` or `beast-eval` is below 85%; more than an hour, so CI does not run it. Needs `cargo install cargo-mutants --version 27.1.0 --locked` ([ADR 0070](docs/en/decisions/0070-mutation-testing.md)) |
| `cargo xtask fuzz-smoke` | lints the fuzz targets in `fuzz/` and runs each one from an empty corpus with a fixed libFuzzer seed and 200 000 runs; needs `cargo-fuzz` and the nightly named in `fuzz/rust-toolchain.toml` ([ADR 0028](docs/en/decisions/0028-fuzzing-toolchain-and-short-run.md)) |

CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) runs `cargo xtask verify` on every push
to `main` and on every pull request, and `cargo xtask proptest-random`, `cargo xtask perft-deep`,
`cargo xtask bench`, `cargo xtask fuzz-smoke`, `cargo xtask coverage` and `cargo xtask match`
as separate jobs; the `match` job builds fastchess from its `v1.8.3-alpha` tag first. `verify` always uses the fixed seed, so only the `proptest-random` job can fail
on a case that no earlier run reached; its log names the seed.

### Fuzzing

`fuzz/` holds the `cargo-fuzz` targets `from_fen`, `parse_uci_move`, `parse_san` and
`uci_command`. It is a
workspace of its own whose `rust-toolchain.toml` names a nightly of a fixed date, because libFuzzer
needs nightly compiler flags; the rest of the project stays on stable. Install the tool once:

```bash
cargo install cargo-fuzz --version 0.13.2 --locked
```

A long run of one target is started by hand from `fuzz/`, where that nightly applies, with a time
limit in seconds; it keeps its corpus in `fuzz/corpus/` and a crashing input in `fuzz/artifacts/`,
neither of which is committed:

```bash
cargo fuzz run parse_san -- -max_total_time=3600
```

A crash becomes a named unit test of the parser in the same change as the fix. On Windows the
targets also need the C++ address sanitizer component of Visual Studio
(`Microsoft.VisualStudio.Component.VC.ASAN`). `cargo xtask fuzz-smoke` finds its runtime
`clang_rt.asan_dynamic-x86_64.dll` with `vswhere` and puts its directory on `PATH`; a long run by
hand needs that directory, `VC\Tools\MSVC\<version>\bin\Hostx64\x64` of the Visual Studio
install, on `PATH` too, for example in the Developer PowerShell of Visual Studio. CI runs the short
run on Linux.

Git hooks in [`.githooks/`](.githooks) run the same checks locally: `pre-commit` runs
`cargo fmt --all --check`, `pre-push` runs `cargo xtask verify`. Enable them once per clone:

```bash
git config core.hooksPath .githooks
```

## Documentation

- [Results](docs/en/results.md): the answers to the research questions from E1 to E3, with 95%
  intervals and charts (Ukrainian: [docs/ua/results.md](docs/ua/results.md))
- [Design doc](docs/en/design.md) (Ukrainian original: [docs/ua/design.md](docs/ua/design.md))
- [Architecture](ARCHITECTURE.md): crates, allowed dependencies, where to find things
- [Architecture decisions](docs/en/decisions/) (MADR 4; Ukrainian originals in
  [docs/ua/decisions/](docs/ua/decisions/))

## License

Licensed under the [MIT license](LICENSE).
