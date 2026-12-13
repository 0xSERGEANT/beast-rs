//! `cargo xtask bench`: the regression bench of `beast-search` in a release build. Its last line,
//! `bench: <total> nodes`, is the fingerprint of the search (ADR 0040, ADR 0042).

use std::path::Path;

use anyhow::Result;

pub fn run(root: &Path) -> Result<()> {
    crate::verify::cargo(
        root,
        &[
            "run",
            "--package",
            "beast-search",
            "--release",
            "--locked",
            "--example",
            "bench",
        ],
    )
}
