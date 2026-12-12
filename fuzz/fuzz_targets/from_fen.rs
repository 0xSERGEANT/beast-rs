//! Fuzz target: `Position::from_fen` never panics, and every position it accepts prints a FEN that
//! reads back as the same position (ADR 0019).

#![no_main]

use beast_core::position::Position;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(position) = Position::from_fen(text) {
        let fen = position.to_fen();
        assert_eq!(Position::from_fen(&fen).as_ref(), Ok(&position), "{text:?}");
    }
});
