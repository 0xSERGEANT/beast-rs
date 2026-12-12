//! Fuzz target: `Position::parse_uci_move` never panics, and a move it accepts is legal and prints
//! as the text it was read from.

#![no_main]

use beast_core::position::Position;
use libfuzzer_sys::fuzz_target;

/// Kiwipete, with castling both ways, en passant and many captures, and a position where a pawn
/// can promote with or without a capture.
const POSITIONS: [&str; 2] = [
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "1r2k3/P1P5/8/8/8/8/6p1/4K2R b K - 0 1",
];

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let fixed = POSITIONS
        .iter()
        .filter_map(|fen| Position::from_fen(fen).ok());
    for position in std::iter::once(Position::startpos()).chain(fixed) {
        if let Ok(mv) = position.parse_uci_move(text) {
            assert!(position.is_legal(mv), "{text:?} in {position:?}");
            assert_eq!(mv.to_uci(), text, "in {position:?}");
        }
    }
});
