//! Perft: the number of leaf nodes of the tree of legal moves to a fixed depth, compared with the
//! reference values of the Chess Programming Wiki (`Perft_Results`) for the starting position,
//! Kiwipete and positions 3 to 6. Any wrong, missing or extra move in any position of the tree
//! changes the count.
//!
//! Depths 1 to 5 run with the ordinary tests. Depth 6, about 16 billion nodes, is too slow for a
//! debug build and runs in release with `cargo xtask perft-deep`; position 5 has no depth 6
//! reference value.
//!
//! Only the public Position API is used, as the layers above `beast-core` see it.

use beast_core::position::{All, Position};
use beast_core::types::MoveList;

/// A position with its reference node counts, `nodes[d - 1]` for depth `d`.
struct Case {
    /// The FEN of the position.
    fen: &'static str,
    /// The reference perft values from depth 1 on.
    nodes: &'static [u64],
}

/// The starting position.
const START: Case = Case {
    fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    nodes: &[20, 400, 8_902, 197_281, 4_865_609, 119_060_324],
};

/// Position 2, Kiwipete: castling, en passant, promotions and pins.
const KIWIPETE: Case = Case {
    fen: "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    nodes: &[48, 2_039, 97_862, 4_085_603, 193_690_690, 8_031_647_685],
};

/// Position 3: an endgame with en passant pins along the rank.
const POSITION_3: Case = Case {
    fen: "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    nodes: &[14, 191, 2_812, 43_238, 674_624, 11_030_083],
};

/// Position 4: promotions, castling rights and checks from the first move on.
const POSITION_4: Case = Case {
    fen: "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    nodes: &[6, 264, 9_467, 422_333, 15_833_292, 706_045_033],
};

/// Position 5: a promotion with check and castling through attacks.
const POSITION_5: Case = Case {
    fen: "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    nodes: &[44, 1_486, 62_379, 2_103_487, 89_941_194],
};

/// Position 6: a quiet middlegame full of pieces.
const POSITION_6: Case = Case {
    fen: "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
    nodes: &[46, 2_079, 89_890, 3_894_594, 164_075_551, 6_923_051_137],
};

/// Every case.
const CASES: [&Case; 6] = [
    &START,
    &KIWIPETE,
    &POSITION_3,
    &POSITION_4,
    &POSITION_5,
    &POSITION_6,
];

/// The number of leaf nodes `depth` plies below `position`. At depth 1 it counts the generated
/// moves instead of making them.
fn perft(position: &mut Position, depth: u32) -> u64 {
    let mut moves = MoveList::new();
    position.generate::<All>(&mut moves);
    if depth <= 1 {
        return if depth == 1 { moves.len() as u64 } else { 1 };
    }
    let mut nodes = 0;
    for mv in &moves {
        position.make_move(mv);
        nodes += perft(position, depth - 1);
        position.unmake_move();
    }
    nodes
}

/// The position of `case`.
fn position(case: &Case) -> Position {
    Position::from_fen(case.fen).unwrap_or_else(|err| panic!("{}: {err}", case.fen))
}

/// Asserts the reference values of `case` from depth 1 up to `max_depth`, and that the position
/// comes back unchanged after each count.
fn assert_perft(case: &Case, max_depth: u32) {
    let mut position = position(case);
    let start = position.clone();
    for (depth, &expected) in (1..=max_depth).zip(case.nodes) {
        assert_eq!(
            perft(&mut position, depth),
            expected,
            "depth {depth} of {}",
            case.fen
        );
        assert_eq!(position, start, "{} after depth {depth}", case.fen);
    }
}

/// The starting position to depth 5.
#[test]
fn start_to_depth_5() {
    assert_perft(&START, 5);
}

/// Kiwipete to depth 5.
#[test]
fn kiwipete_to_depth_5() {
    assert_perft(&KIWIPETE, 5);
}

/// Position 3 to depth 5.
#[test]
fn position_3_to_depth_5() {
    assert_perft(&POSITION_3, 5);
}

/// Position 4 to depth 5.
#[test]
fn position_4_to_depth_5() {
    assert_perft(&POSITION_4, 5);
}

/// Position 5 to depth 5.
#[test]
fn position_5_to_depth_5() {
    assert_perft(&POSITION_5, 5);
}

/// Position 6 to depth 5.
#[test]
fn position_6_to_depth_5() {
    assert_perft(&POSITION_6, 5);
}

/// A mirrored position with the colors swapped has the same move tree.
#[test]
fn mirrored_positions_have_the_same_counts() {
    for case in CASES {
        let mut mirrored = position(case).mirrored();
        assert_eq!(
            perft(&mut mirrored, 4),
            case.nodes[3],
            "mirrored {}",
            case.fen
        );
    }
}

/// The starting position at depth 6.
#[test]
#[ignore = "too slow for a debug build; run in release with `cargo xtask perft-deep`"]
fn start_at_depth_6() {
    assert_perft(&START, 6);
}

/// Kiwipete at depth 6.
#[test]
#[ignore = "too slow for a debug build; run in release with `cargo xtask perft-deep`"]
fn kiwipete_at_depth_6() {
    assert_perft(&KIWIPETE, 6);
}

/// Position 3 at depth 6.
#[test]
#[ignore = "too slow for a debug build; run in release with `cargo xtask perft-deep`"]
fn position_3_at_depth_6() {
    assert_perft(&POSITION_3, 6);
}

/// Position 4 at depth 6.
#[test]
#[ignore = "too slow for a debug build; run in release with `cargo xtask perft-deep`"]
fn position_4_at_depth_6() {
    assert_perft(&POSITION_4, 6);
}

/// Position 6 at depth 6.
#[test]
#[ignore = "too slow for a debug build; run in release with `cargo xtask perft-deep`"]
fn position_6_at_depth_6() {
    assert_perft(&POSITION_6, 6);
}
