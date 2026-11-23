//! `cargo xtask perft-deep`: the depth 6 perft tests of `beast-core`, in release mode. They are
//! `#[ignore]`d in the ordinary test run because a debug build is too slow for them.

use std::path::Path;

use anyhow::Result;

pub fn run(root: &Path) -> Result<()> {
    crate::verify::cargo(
        root,
        &[
            "test",
            "--package",
            "beast-core",
            "--release",
            "--locked",
            "--test",
            "perft",
            "--",
            "--ignored",
        ],
    )?;
    println!("perft-deep: depth 6 matches the reference values");
    Ok(())
}
