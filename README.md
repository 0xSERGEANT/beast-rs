# beast-rs

beast-rs is a UCI chess engine written in Rust with an adjustable playing style. A single aggression coefficient in [0, 1] drives six evaluation and search parameters: at 0 the engine plays a calm, material-first game, and as the coefficient rises to 1 it shifts toward initiative and attacks on the king. The engine is built as a reproducible experiment on how aggression changes playing strength and style: it is designed to be single-threaded, deterministic in node-limited mode, and covered by perft, differential, property-based, and fuzz tests.

## Development

Requires [rustup](https://rustup.rs); the toolchain pinned in `rust-toolchain.toml` is installed
automatically on the first `cargo` command.

```bash
cargo xtask verify
```

runs every project check: formatting, clippy with warnings denied, and tests. CI
([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) runs the same command on every push to
`main` and on every pull request.

## Documentation

- [Design doc](docs/en/design.md) (Ukrainian original: [docs/ua/design.md](docs/ua/design.md))

## License

Licensed under the [MIT license](LICENSE).
