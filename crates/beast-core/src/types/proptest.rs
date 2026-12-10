//! The proptest configuration shared by the property tests of `beast-core` (ADR 0026): the random
//! generator starts from a fixed seed unless `PROPTEST_RNG_SEED` names another, and failures are
//! not written to `proptest-regressions` files. A case a property test finds becomes a named unit
//! test instead.

use proptest::test_runner::{Config, RngSeed};

/// The seed of every property test in `beast-core` when `PROPTEST_RNG_SEED` is not set: the ASCII
/// bytes of `beast_rs`.
const SEED: u64 = 0x6265_6173_745f_7273;

/// The settings of every property test: proptest's defaults, which read the `PROPTEST_*`
/// environment variables, with [`SEED`] when no seed was given and failure persistence off.
pub(crate) fn config() -> Config {
    shared(&Config::default())
}

/// `base` with the seed fixed to [`SEED`] unless `base` already has a fixed one, and without
/// failure persistence.
fn shared(base: &Config) -> Config {
    let rng_seed = match base.rng_seed {
        RngSeed::Random => RngSeed::Fixed(SEED),
        given @ RngSeed::Fixed(_) => given,
    };
    Config {
        rng_seed,
        failure_persistence: None,
        ..base.clone()
    }
}

#[cfg(test)]
mod tests {
    //! The shared configuration, checked on configurations built in the test rather than on the
    //! environment of the process, which other tests share.

    use proptest::test_runner::FileFailurePersistence;

    use super::*;

    /// Without `PROPTEST_RNG_SEED`, proptest's default is a random seed; the shared
    /// configuration replaces it with the fixed one.
    #[test]
    fn fixed_seed_by_default() {
        let base = Config {
            rng_seed: RngSeed::Random,
            ..Config::default()
        };
        assert_eq!(shared(&base).rng_seed, RngSeed::Fixed(SEED));
    }

    /// A seed given through `PROPTEST_RNG_SEED`, which proptest's default reads as a fixed seed,
    /// is kept.
    #[test]
    fn given_seed_is_kept() {
        let base = Config {
            rng_seed: RngSeed::Fixed(7),
            ..Config::default()
        };
        assert_eq!(shared(&base).rng_seed, RngSeed::Fixed(7));
    }

    /// No failure is written to a regression file, even when the base configuration would.
    #[test]
    fn failure_persistence_is_off() {
        let base = Config::with_failure_persistence(FileFailurePersistence::default());
        assert!(base.failure_persistence.is_some());
        assert!(shared(&base).failure_persistence.is_none());
        assert!(config().failure_persistence.is_none());
    }
}
