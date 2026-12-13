//! Fuzz target: the UCI parser and the FEN repair of `beast-uci` never panic, a line reads as the
//! same command whatever whitespace separates its words, and a repaired FEN needs no more repair.

#![no_main]

use beast_uci::{parse, repair_fen};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(line) = std::str::from_utf8(data) else {
        return;
    };
    let command = parse(line);
    let spaced = line.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(parse(&spaced), command, "{line:?}");
    let repaired = repair_fen(line);
    assert_eq!(repair_fen(&repaired), repaired, "{line:?}");
});
