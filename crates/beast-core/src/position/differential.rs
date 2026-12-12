//! The differential test of the Position API against the `shakmaty` crate (section 13 of the
//! design doc, ADR 0006). Along random games from the standard perft positions, and in a few
//! positions chosen for one rule each, both libraries must agree on the FEN, check, insufficient
//! material and the set of legal moves; for every legal move also on `gives_check` and
//! `is_capture`, and the SAN that `shakmaty` writes must read back as the same move.
//!
//! `shakmaty` is an independent implementation of the same rules, so a mistake that both share is
//! the only kind this test cannot find. It knows nothing of SEE or the null move, which other tests
//! cover.

use std::collections::BTreeSet;

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use shakmaty::fen::Fen;
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, EnPassantMode, Position as _};

use super::{All, Position};
use crate::testing::{KIWIPETE, position};
use crate::types::{Move, MoveList};

/// The start positions of the random games: the starting position, Kiwipete and positions 3 to 6
/// of the Chess Programming Wiki, the same as the perft tests.
const STARTS: [&str; 6] = [
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    KIWIPETE,
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
];

/// The `shakmaty` position of `fen`, which the test knows to be valid.
fn reference(fen: &str) -> Chess {
    let parsed: Fen = fen.parse().unwrap_or_else(|err| panic!("{fen}: {err}"));
    parsed
        .into_position(CastlingMode::Standard)
        .unwrap_or_else(|err| panic!("{fen}: {err}"))
}

/// Compares `ours` with `theirs`, the same position in `shakmaty`, and returns the UCI text of the
/// legal moves in sorted order.
fn compare(ours: &Position, theirs: &Chess) -> Result<Vec<String>, TestCaseError> {
    // `EnPassantMode::Legal` writes the en passant square only when a capture on it is legal, as
    // `to_fen` does (ADR 0015).
    let fen = ours.to_fen();
    prop_assert_eq!(
        &fen,
        &Fen::from_position(theirs, EnPassantMode::Legal).to_string()
    );
    prop_assert_eq!(ours.in_check(), theirs.is_check(), "check in {}", fen);
    prop_assert_eq!(
        ours.has_insufficient_material(),
        theirs.is_insufficient_material(),
        "insufficient material in {}",
        fen
    );
    let mut list = MoveList::new();
    ours.generate::<All>(&mut list);
    let our_moves: BTreeSet<String> = list.iter().map(Move::to_uci).collect();
    let their_moves = theirs.legal_moves();
    let their_uci: BTreeSet<String> = their_moves
        .iter()
        .map(|&m| UciMove::from_standard(m).to_string())
        .collect();
    prop_assert_eq!(&our_moves, &their_uci, "legal moves in {}", fen);
    for &m in &their_moves {
        let uci = UciMove::from_standard(m).to_string();
        let mv = ours
            .parse_uci_move(&uci)
            .map_err(|err| TestCaseError::fail(format!("{uci} in {fen}: {err:?}")))?;
        let mut after = theirs.clone();
        after.play_unchecked(m);
        prop_assert_eq!(ours.gives_check(mv), after.is_check(), "{} in {}", uci, fen);
        prop_assert_eq!(ours.is_capture(mv), m.is_capture(), "{} in {}", uci, fen);
        let san = SanPlus::from_move(theirs.clone(), m).to_string();
        prop_assert_eq!(ours.parse_san(&san), Ok(mv), "{} in {}", san, fen);
    }
    Ok(our_moves.into_iter().collect())
}

/// Positions chosen for one rule each agree with `shakmaty`: an en passant capture whose pawn is
/// pinned along the rank, two capturers of which one is pinned, checks by the castling rook and
/// through en passant, promotions with and without capture, castling out of and through check,
/// and minor pieces with and without enough material to mate.
#[test]
fn chosen_positions_agree() {
    for fen in [
        "8/8/8/K1pP3r/8/8/8/7k w - c6 0 1",
        "4r3/8/8/2PpP3/8/8/8/k3K3 w - d6 0 1",
        "5k2/8/8/8/8/8/8/4K2R w K - 0 1",
        "8/8/8/1k1pP2R/8/8/8/4K3 w - d6 0 1",
        "1r2k3/P1P5/8/8/8/8/6p1/4K2R b K - 0 1",
        "r3k2r/8/8/8/4q3/8/8/R3K2R w KQkq - 0 1",
        "r3k2r/8/8/8/8/5q2/8/R3K2R w KQkq - 0 1",
        "4k3/8/8/8/8/8/8/2B1KB2 w - - 0 1",
        "4k3/8/8/8/8/8/8/B1B1K3 w - - 0 1",
        "4k1b1/8/8/8/8/8/8/2B1K3 w - - 0 1",
        "4k1n1/8/8/8/8/8/8/1N2K3 w - - 0 1",
    ] {
        if let Err(err) = compare(&position(fen), &reference(fen)) {
            panic!("{err}");
        }
    }
}

proptest! {
    #![proptest_config(crate::types::proptest::config())]

    /// Along random games from the standard positions, every position agrees with `shakmaty`.
    #[test]
    fn random_games_agree_with_shakmaty(
        start in 0..STARTS.len(),
        choices in prop::collection::vec(any::<usize>(), 0..80),
    ) {
        let mut ours = position(STARTS[start]);
        let mut theirs = reference(STARTS[start]);
        for choice in choices {
            let moves = compare(&ours, &theirs)?;
            let Some(uci) = moves.get(choice % moves.len().max(1)) else {
                break;
            };
            let mv = ours
                .parse_uci_move(uci)
                .map_err(|err| TestCaseError::fail(format!("{uci}: {err:?}")))?;
            ours.make_move(mv);
            let m = uci
                .parse::<UciMove>()
                .ok()
                .and_then(|parsed| parsed.to_move(&theirs).ok())
                .ok_or_else(|| TestCaseError::fail(format!("shakmaty rejects {uci}")))?;
            theirs.play_unchecked(m);
        }
        compare(&ours, &theirs)?;
    }
}
