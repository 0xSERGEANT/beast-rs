//! `cargo xtask proptest-random`: the tests of the workspace with a new proptest seed (ADR 0026,
//! ADR 0034).
//! The ordinary run uses the fixed seed of the shared configuration; this command lets the
//! property tests explore cases that seed never reaches, and prints the seed first so that a
//! failure can be repeated.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::path::Path;

use anyhow::Result;

pub fn run(root: &Path) -> Result<()> {
    let seed = new_seed();
    println!("proptest-random: seed {seed}");
    println!("proptest-random: repeat with PROPTEST_RNG_SEED={seed} cargo test --workspace");
    let seed = seed.to_string();
    crate::verify::cargo_with_env(
        root,
        &["test", "--workspace", "--locked"],
        ("PROPTEST_RNG_SEED", &seed),
    )?;
    println!("proptest-random: every property holds with seed {seed}");
    Ok(())
}

/// A seed that differs from run to run: the standard library draws the keys of every new
/// [`RandomState`] from the operating system.
fn new_seed() -> u64 {
    RandomState::new().hash_one(0_u8)
}
