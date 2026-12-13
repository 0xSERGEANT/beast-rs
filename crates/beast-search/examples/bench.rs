//! The regression bench (ADR 0040, ADR 0042): twelve positions, each searched to a fixed depth
//! with `ClassicalEval` and `ClassicalPolicy` after the tables are cleared. The total node count
//! is the fingerprint of the search; it changes whenever the search does, and is the same on
//! every machine and in every build. `cargo xtask bench` runs it in release.

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use beast_core::position::Position;
use beast_core::types::{Depth, Move};
use beast_eval::{ClassicalEval, EvalParams};
use beast_search::{ClassicalPolicy, Limits, Searcher};

/// The depth every position is searched to.
const DEPTH: i32 = 6;

/// The size of the transposition table, in megabytes.
const TT_SIZE_MB: usize = 16;

/// The six perft positions of `beast-core` and six middlegame positions after common openings.
const POSITIONS: [&str; 12] = [
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
    // A closed Spanish game.
    "r1bq1rk1/2p1bppp/p1np1n2/1p2p3/4P3/1BP2N1P/PP1P1PP1/RNBQR1K1 b - - 0 9",
    // A declined queen's gambit.
    "r1bq1rk1/pp1nbppp/2p1pn2/3p2B1/2PP4/2NBPN2/PP3PPP/R2QK2R w KQ - 0 8",
    // A Sicilian with e5.
    "rnbqkb1r/1p3ppp/p2p1n2/4p3/4P3/1NN1B3/PPP2PPP/R2QKB1R b KQkq - 1 7",
    // A King's Indian.
    "rnbq1rk1/ppp1ppbp/3p1np1/8/2PPP3/2N2N2/PP2BPPP/R1BQK2R b KQ - 1 6",
    // A French with the bishop on b4.
    "rnbqk2r/ppp2ppp/4pn2/3p4/1b1PP3/2N5/PPP2PPP/R1BQKBNR w KQkq - 2 5",
    // A Caro-Kann with the bishop on f5.
    "rn1qkbnr/pp2pppp/2p5/5b2/3PN3/8/PPP2PPP/R1BQKBNR w KQkq - 1 5",
];

fn main() {
    let mut searcher = Searcher::new(
        ClassicalEval::new(EvalParams::default()),
        ClassicalPolicy,
        TT_SIZE_MB,
    );
    let limits = Limits {
        depth: Some(Depth::new(DEPTH)),
        ..Limits::default()
    };
    let stop = AtomicBool::new(false);
    let start = Instant::now();
    let mut total = 0;
    for (index, fen) in POSITIONS.iter().enumerate() {
        let mut pos = Position::from_fen(fen).unwrap_or_else(|error| panic!("{fen}: {error}"));
        searcher.clear();
        let result = searcher.search(&mut pos, &limits, &stop, &mut ());
        let best = result
            .best
            .map_or_else(|| "(none)".to_owned(), Move::to_uci);
        println!(
            "position {:>2}: {:>9} nodes, bestmove {best}, score {}",
            index + 1,
            result.nodes,
            result.score.to_uci()
        );
        total += result.nodes;
    }
    let seconds = start.elapsed().as_secs_f64();
    eprintln!("{seconds:.2} s");
    println!("bench: {total} nodes");
}
