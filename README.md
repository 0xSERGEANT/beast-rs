# beast-rs

beast-rs is a UCI chess engine written in Rust with an adjustable playing style. A single aggression coefficient in [0, 1] drives six evaluation and search parameters: at 0 the engine plays a calm, material-first game, and as the coefficient rises to 1 it shifts toward initiative and attacks on the king. The engine is built as a reproducible experiment on how aggression changes playing strength and style: it is designed to be single-threaded, deterministic in node-limited mode, and covered by perft, differential, property-based, and fuzz tests.

## Development

Requires [rustup](https://rustup.rs); the toolchain pinned in `rust-toolchain.toml` is installed
automatically on the first `cargo` command.

| Command | What it does |
| --- | --- |
| `cargo xtask verify` | every project check: formatting, clippy with warnings denied, tests, the tests of `beast-core` in a release build (where `debug_assert!` is off), rustdoc with warnings denied, `arch`, `docs` |
| `cargo xtask arch` | compares workspace crates, their dependencies and types with [ARCHITECTURE.md](ARCHITECTURE.md) |
| `cargo xtask docs` | checks that `docs/ua/` and `docs/en/` mirror each other (same files; same headings per level, tables and code blocks) and that relative links in Markdown files resolve |
| `cargo xtask proptest-random` | runs the tests of `beast-core` with a new proptest seed and prints it first; `PROPTEST_RNG_SEED=<seed> cargo test -p beast-core` repeats a failure ([ADR 0026](docs/en/decisions/0026-property-test-seeds-and-found-cases.md)) |
| `cargo xtask perft-deep` | runs the depth 6 perft tests of `beast-core` in release mode; they are too slow for the debug build of the ordinary test run, which skips them |

CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) runs `cargo xtask verify` on every push
to `main` and on every pull request, and `cargo xtask proptest-random` and `cargo xtask perft-deep`
as separate jobs. `verify` always uses the fixed seed, so only the `proptest-random` job can fail
on a case that no earlier run reached; its log names the seed.

Git hooks in [`.githooks/`](.githooks) run the same checks locally: `pre-commit` runs
`cargo fmt --all --check`, `pre-push` runs `cargo xtask verify`. Enable them once per clone:

```bash
git config core.hooksPath .githooks
```

## Documentation

- [Design doc](docs/en/design.md) (Ukrainian original: [docs/ua/design.md](docs/ua/design.md))
- [Architecture](ARCHITECTURE.md): crates, allowed dependencies, where to find things
- [Architecture decisions](docs/en/decisions/) (MADR 4; Ukrainian originals in
  [docs/ua/decisions/](docs/ua/decisions/))

## License

Licensed under the [MIT license](LICENSE).
