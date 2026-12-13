//! The differential test of the design doc, section 10: the engine with the neutral profile,
//! `StylePolicy` and the weights of `eval_params`, with its own side set as the engine sets it,
//! must search exactly like the classical engine, `ClassicalPolicy` and the default weights: the
//! same move, the same score, the same number of nodes, iteration by iteration, on node-limited
//! searches.

use std::sync::atomic::AtomicBool;

use beast_core::position::Position;
use beast_core::test_support::{config, positions};
use beast_core::types::{Depth, Move, Score};
use beast_eval::{ClassicalEval, EvalParams};
use beast_search::{
    ClassicalPolicy, IterationInfo, Limits, SearchObserver, SearchResult, Searcher,
};
use beast_style::{StylePolicy, StyleProfile};
use proptest::prelude::*;

/// The positions of the test: the twelve of the regression bench and four more, a mate, a pawn
/// ending, an attack on a castled king and a position where every move hits the king zone.
const POSITIONS: [&str; 16] = [
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
    "r1bq1rk1/2p1bppp/p1np1n2/1p2p3/4P3/1BP2N1P/PP1P1PP1/RNBQR1K1 b - - 0 9",
    "r1bq1rk1/pp1nbppp/2p1pn2/3p2B1/2PP4/2NBPN2/PP3PPP/R2QK2R w KQ - 0 8",
    "rnbqkb1r/1p3ppp/p2p1n2/4p3/4P3/1NN1B3/PPP2PPP/R2QKB1R b KQkq - 1 7",
    "rnbq1rk1/ppp1ppbp/3p1np1/8/2PPP3/2N2N2/PP2BPPP/R1BQK2R b KQ - 1 6",
    "rnbqk2r/ppp2ppp/4pn2/3p4/1b1PP3/2N5/PPP2PPP/R1BQKBNR w KQkq - 2 5",
    "rn1qkbnr/pp2pppp/2p5/5b2/3PN3/8/PPP2PPP/R1BQKBNR w KQkq - 1 5",
    "6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1",
    "8/8/4k3/8/2p5/8/1P2K3/8 w - - 0 1",
    "r1bq1rk1/pppp1ppp/2n2n2/2b1p1N1/2B1P3/3P4/PPP2PPP/RNBQK2R w KQ - 0 6",
    "6k1/5p1p/6pQ/8/8/8/5PPP/6K1 w - - 0 1",
];

/// The nodes of each search of a fixed position.
const NODES: u64 = 10_000;

/// What an iteration reports, without the time, which differs from run to run.
type Report = (Depth, Score, u64, Vec<Move>);

/// The reports of a search.
#[derive(Default)]
struct Reports(Vec<Report>);

/// Keeps every report but its time.
impl SearchObserver for Reports {
    fn on_iteration(&mut self, info: &IterationInfo) {
        self.0
            .push((info.depth, info.score, info.nodes, info.pv.clone()));
    }
}

/// The two engines, side by side.
struct Pair {
    /// The classical engine.
    classical: Searcher<ClassicalEval, ClassicalPolicy>,
    /// The engine of the neutral profile, as `beast-engine` builds it.
    neutral: Searcher<ClassicalEval, StylePolicy>,
}

impl Pair {
    /// Both engines, new, with transposition tables of 4 MB.
    fn new() -> Self {
        let profile = StyleProfile::NEUTRAL;
        Self {
            classical: Searcher::new(ClassicalEval::default(), ClassicalPolicy, 4),
            neutral: Searcher::new(
                ClassicalEval::new(profile.eval_params(&EvalParams::default())),
                StylePolicy::new(profile),
                4,
            ),
        }
    }

    /// Searches `pos` with both engines within `nodes` nodes, the neutral one with the side to
    /// move as its own side, and returns both results and reports.
    fn search(&mut self, pos: &Position, nodes: u64) -> [(SearchResult, Vec<Report>); 2] {
        let limits = Limits {
            nodes: Some(nodes),
            ..Limits::default()
        };
        let stop = AtomicBool::new(false);
        let mut classical = Reports::default();
        let mut copy = pos.clone();
        let classical_result = self
            .classical
            .search(&mut copy, &limits, &stop, &mut classical);
        self.neutral
            .eval_mut()
            .set_own_side(Some(pos.side_to_move()));
        let mut neutral = Reports::default();
        let mut copy = pos.clone();
        let neutral_result = self.neutral.search(&mut copy, &limits, &stop, &mut neutral);
        [(classical_result, classical.0), (neutral_result, neutral.0)]
    }
}

/// The position of `fen`, which the test knows to be valid.
fn position(fen: &str) -> Position {
    Position::from_fen(fen).unwrap_or_else(|error| panic!("{fen}: {error}"))
}

/// The neutral profile gives the default weights and an evaluation equal to the classical one
/// for either own side.
#[test]
fn neutral_evaluation_is_classical() {
    let params = StyleProfile::NEUTRAL.eval_params(&EvalParams::default());
    assert_eq!(params, EvalParams::default());
    let classical = ClassicalEval::default();
    for fen in POSITIONS {
        let pos = position(fen);
        let expected = classical.evaluate_traced(&pos);
        for side in [
            beast_core::types::Color::White,
            beast_core::types::Color::Black,
        ] {
            let mut neutral = ClassicalEval::new(params.clone());
            neutral.set_own_side(Some(side));
            assert_eq!(neutral.evaluate_traced(&pos), expected, "{fen}");
        }
    }
}

/// On every position, one after another with the tables carried over, and on each a second time
/// with warm tables, the neutral engine reports the same iterations and ends with the same move,
/// score and nodes as the classical engine.
#[test]
fn neutral_search_is_classical() {
    let mut pair = Pair::new();
    let mut distinct_moves = Vec::new();
    for round in 0..2 {
        for fen in POSITIONS {
            let [(classical, classical_reports), (neutral, neutral_reports)] =
                pair.search(&position(fen), NODES);
            assert_eq!(neutral_reports, classical_reports, "{fen}, round {round}");
            assert_eq!(neutral, classical, "{fen}, round {round}");
            assert_eq!(neutral.nodes, NODES, "{fen}");
            assert!(neutral.depth >= Depth::new(3), "{fen}: {:?}", neutral.depth);
            distinct_moves.push(neutral.best);
        }
    }
    // The positions are searched for real: a mate is found, and the moves vary.
    let [(mate, _), _] = Pair::new().search(&position(POSITIONS[12]), NODES);
    assert!(mate.score.is_mate(), "{:?}", mate.score);
    distinct_moves.sort_by_key(|mv| mv.map(Move::to_uci));
    distinct_moves.dedup();
    assert!(distinct_moves.len() > 10, "{distinct_moves:?}");
}

/// Random positions searched per run: fewer than the other property tests, since each case is
/// two searches.
const RANDOM_CASES: u32 = 64;

proptest! {
    #![proptest_config(ProptestConfig { cases: RANDOM_CASES, ..config() })]

    /// On random positions, new engines search alike.
    #[test]
    fn neutral_search_is_classical_on_random_positions(pos in positions()) {
        let [(classical, classical_reports), (neutral, neutral_reports)] =
            Pair::new().search(&pos, 2_000);
        prop_assert_eq!(neutral_reports, classical_reports, "{:?}", pos);
        prop_assert_eq!(neutral, classical, "{:?}", pos);
    }
}
