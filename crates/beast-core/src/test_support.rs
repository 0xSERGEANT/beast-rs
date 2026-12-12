//! Support for the property tests of every crate of the workspace (ADR 0026, ADR 0034), compiled
//! for the tests of `beast-core` and, in other crates, through the `test-support` feature that
//! their `dev-dependencies` enable.
//!
//! [`config`] is the proptest configuration of every property test: the random generator starts
//! from a fixed seed unless `PROPTEST_RNG_SEED` names another, and failures are not written to
//! `proptest-regressions` files; a case a property test finds becomes a named unit test instead.
//! [`positions`] makes random positions by playing random legal moves from
//! [`START_POSITIONS`].

use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

use crate::position::{All, Position};
use crate::types::MoveList;

/// The seed of every property test in `beast-core` when `PROPTEST_RNG_SEED` is not set: the ASCII
/// bytes of `beast_rs`.
const SEED: u64 = 0x6265_6173_745f_7273;

/// The settings of every property test: proptest's defaults, which read the `PROPTEST_*`
/// environment variables, with [`SEED`] when no seed was given and failure persistence off.
#[must_use]
pub fn config() -> Config {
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

/// The start positions of the random games: the starting position, Kiwipete and positions 3 to 6
/// of the Chess Programming Wiki, the positions of the perft tests.
pub const START_POSITIONS: [&str; 6] = [
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
];

/// The longest random game that [`positions`] plays, in plies.
const MAX_PLIES: usize = 60;

/// Positions reached by up to [`MAX_PLIES`] random legal moves from one of [`START_POSITIONS`];
/// a game stops early at mate or stalemate. Shrinking shortens the game and moves the choices
/// toward the first legal move.
pub fn positions() -> impl Strategy<Value = Position> {
    (
        0..START_POSITIONS.len(),
        prop::collection::vec(any::<usize>(), 0..=MAX_PLIES),
    )
        .prop_map(|(start, choices)| play(START_POSITIONS[start], &choices))
}

/// The position after playing, from `fen`, the legal move with index `choice` modulo the number
/// of legal moves for each of `choices`, stopping when no move is left.
fn play(fen: &str, choices: &[usize]) -> Position {
    // Invariant: every FEN of `START_POSITIONS` is valid, which `start_positions_are_valid`
    // checks.
    let mut position = Position::from_fen(fen).expect("a start position is a valid FEN");
    for &choice in choices {
        let mut moves = MoveList::new();
        position.generate::<All>(&mut moves);
        let Some(mv) = moves.iter().nth(choice % moves.len().max(1)) else {
            break;
        };
        position.make_move(mv);
    }
    position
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

    /// Every start position is a valid FEN.
    #[test]
    fn start_positions_are_valid() {
        for fen in START_POSITIONS {
            assert!(Position::from_fen(fen).is_ok(), "{fen}");
        }
    }

    /// A game without choices is its start position, and choices that run past mate stop there.
    #[test]
    fn games_follow_the_choices() {
        assert_eq!(play(START_POSITIONS[0], &[]), Position::startpos());
        let fools_mate = ["f2f3", "e7e5", "g2g4", "d8h4"];
        let mut position = Position::startpos();
        let mut choices = Vec::new();
        for uci in fools_mate {
            let mut moves = MoveList::new();
            position.generate::<All>(&mut moves);
            let index = moves
                .iter()
                .position(|mv| mv.to_uci() == uci)
                .unwrap_or_default();
            choices.push(index);
            position.make_move(moves.iter().nth(index).unwrap_or_else(|| panic!("{uci}")));
        }
        choices.extend([0, 1, 2]);
        assert_eq!(play(START_POSITIONS[0], &choices), position);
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
