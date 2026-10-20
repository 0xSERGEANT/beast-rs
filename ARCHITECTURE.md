# Architecture

The file describes what the repository contains now; the target design is in
[docs/en/design.md](docs/en/design.md). Engine crates are added to the table below by the steps
that create them.

## Crates and allowed dependencies

`cargo xtask arch` reads this table and compares it with the workspace crates reported by
`cargo metadata`: their dependencies on each other (normal, build, and dev) and their type (`lib`,
`bin`, or `lib + bin`). The check fails in both directions: a crate or dependency that exists but
is not listed, a crate or dependency that is listed but does not exist, and a type that differs.

| Crate | Allowed dependencies | Type |
| --- | --- | --- |
| `xtask` | — | bin |
