//! The proptest configuration shared by the property tests of `beast-core`: the random generator starts
//! from a fixed seed, so every run explores the same cases and a failure reproduces exactly.

use proptest::test_runner::{Config, RngSeed};

/// The seed of every property test in `beast-core`: the ASCII bytes of `beast_rs`.
const SEED: u64 = 0x6265_6173_745f_7273;

/// Default proptest settings with the generator seeded by [`SEED`].
pub(crate) fn config() -> Config {
    Config {
        rng_seed: RngSeed::Fixed(SEED),
        ..Config::default()
    }
}
