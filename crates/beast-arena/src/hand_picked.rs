//! Tests of the metrics on hand-picked PGN games, whose counts are worked out by hand in the doc
//! comment of each test, and of the statistics on synthetic results whose answers come from the
//! formulas of ADR 0063 worked out apart from this code (ADR 0062, ADR 0063).
//!
//! The games are in `crates/beast-arena/tests/data/`, one file per metric; in every game the
//! configuration is `a` and the opponent `b`, with either color.

use std::path::Path;

use beast_core::types::Color;

use crate::metrics::{
    Counts, GameRow, MatchRow, Outcome, games_csv, measure_pgn, parse_games_csv, summarize,
};
use crate::plan::Match;
use crate::stats::{Interval, MatchStats, match_stats, stats_csv};

/// The match of `a` against `b` that every hand-picked game belongs to.
fn a_vs_b() -> Match {
    Match {
        name: "a-vs-b".to_owned(),
        configuration: "a".to_owned(),
        opponent: "b".to_owned(),
        games: 2,
        profile: "a.toml".to_owned(),
        opponent_profile: Some("b.toml".to_owned()),
        stockfish_elo: None,
        pgn: "a-vs-b.pgn".to_owned(),
    }
}

/// The rows and the games left out of the hand-picked PGN `file`, and the metrics of the match.
fn measured(file: &str) -> (Vec<GameRow>, u32, MatchRow) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(file);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let game_match = a_vs_b();
    let (rows, left_out) =
        measure_pgn(&text, &game_match).unwrap_or_else(|error| panic!("{file}: {error:#}"));
    let summary =
        summarize(&game_match, &rows, left_out).unwrap_or_else(|error| panic!("{error:#}"));
    (rows, left_out, summary)
}

/// The counts of every row, in the order of the file.
fn counts(rows: &[GameRow]) -> Vec<Counts> {
    rows.iter().map(|row| row.counts).collect()
}

/// The counts of one game: plies, moves of `a`, sacrifices, king pressure.
const fn game(plies: u32, moves: u32, sacrifices: u32, attackers: u32) -> Counts {
    Counts {
        plies,
        moves,
        sacrifices,
        attackers,
    }
}

/// Whether `actual` is `expected` to nine decimals.
fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-9
}

/// `sacrifices.pgn`:
///
/// * A Greek gift, `a` with White, 20 plies. Of its 10 moves only `8. Bxh7+` is a sacrifice: the
///   bishop takes a pawn, 100, and nothing of White defends h7, so the king takes the bishop,
///   300, and the exchange ends at −200. `10. Bxe7 Qxe7` is an even trade, 0, and every other
///   move goes to a square that no black piece attacks.
/// * `a` with Black gives the exchange, 5 plies: `1... Rxd3 2. exd3` is 300 for 500, −200, a
///   sacrifice; `2... c4 3. dxc4` loses a pawn, exactly −100, which is not one; `3... Ke7` is
///   safe. 3 moves, 1 sacrifice.
/// * `a` with White plays en passant, promotes on b8 where the rook takes the queen at once, and
///   castles, 6 plies: none of the three is a sacrifice, since `see_ge` answers castling, en
///   passant and promotions by the threshold alone.
/// * `b` with Black gives its queen on d2, where the rook takes it, 3 plies: a sacrifice of the
///   opponent, so `a` has 1 move and no sacrifice.
/// * A game without a result is replayed and left out.
///
/// So 17 moves with 2 sacrifices, a rate of 2/17.
#[test]
fn sacrifice_rate() {
    let (rows, left_out, summary) = measured("sacrifices.pgn");
    let sacrifices: Vec<_> = counts(&rows)
        .iter()
        .map(|c| (c.plies, c.moves, c.sacrifices))
        .collect();
    assert_eq!(sacrifices, [(20, 10, 1), (5, 3, 1), (6, 3, 0), (3, 1, 0)]);
    let colors: Vec<_> = rows.iter().map(|row| row.color).collect();
    assert_eq!(
        colors,
        [Color::White, Color::Black, Color::White, Color::White]
    );
    assert_eq!(left_out, 1);
    assert!(close(summary.sacrifice_rate, 2.0 / 17.0), "{summary:?}");
}

/// `king_pressure.pgn`, the knights, bishops, rooks and queens of `a` that attack a square of
/// the zone of the enemy king after each move of `a`:
///
/// * White, rook, queen and knight against the king on g8, h8, g8, f8, 4 moves: after `1. Ra7`
///   the rook sweeps rank 7, f7 to h7, 1; after `2. Qd3` the queen adds h7 by d3–h7, 2; after
///   `3. Nf3` the knight reaches nothing, 2; after `4. Ng5` the knight hits f7 and the queen no
///   longer reaches the zone of f8, 2. In all 7.
/// * Black, a pawn and a king that touch g2 and f2 next to the white king, 2 moves: 0, since
///   neither counts.
/// * White, a bishop and a knight, 3 moves: `1. Ba3` reaches e7 and f8 of the king on e8, 1;
///   after `2. Nf3` the bishop still reaches e7 of the king on d8, 1; after `3. Ne5` the knight
///   hits d7 of the king on c8 and the bishop nothing, 1. In all 3.
///
/// So 9 moves with 10 attackers, a king pressure of 10/9.
#[test]
fn king_pressure() {
    let (rows, left_out, summary) = measured("king_pressure.pgn");
    let pressure: Vec<_> = rows
        .iter()
        .map(|row| (row.counts.moves, row.counts.attackers))
        .collect();
    assert_eq!(pressure, [(4, 7), (2, 0), (3, 3)]);
    assert_eq!(left_out, 0);
    assert!(close(summary.king_pressure, 10.0 / 9.0), "{summary:?}");
    let sacrifices: u32 = rows.iter().map(|row| row.counts.sacrifices).sum();
    assert_eq!(sacrifices, 0);
}

/// `decisiveness.pgn`: `a` mates with White, is mated with White, draws with Black and is mated
/// with Black, and a fifth game has no result. Three of the four measured games are decisive,
/// one won, one drawn and two lost, whatever the color.
#[test]
fn decisiveness() {
    let (rows, left_out, summary) = measured("decisiveness.pgn");
    let outcomes: Vec<_> = rows.iter().map(|row| (row.color, row.outcome)).collect();
    assert_eq!(
        outcomes,
        [
            (Color::White, Outcome::Win),
            (Color::White, Outcome::Loss),
            (Color::Black, Outcome::Draw),
            (Color::Black, Outcome::Loss),
        ]
    );
    assert_eq!((summary.games, left_out), (4, 1));
    assert!(close(summary.decisiveness, 0.75), "{summary:?}");
}

/// `length.pgn`, the plies played after the FEN: 4 from the start position without a FEN tag,
/// 3 when Black moves first, 2 from a FEN at move 40, whose number does not count, and 0 in a
/// game without a move. The mean is 9/4; `a` made 2, 2, 1 and 0 of the moves.
#[test]
fn game_length() {
    let (rows, _, summary) = measured("length.pgn");
    let plies: Vec<_> = rows
        .iter()
        .map(|row| (row.counts.plies, row.counts.moves))
        .collect();
    assert_eq!(plies, [(4, 2), (3, 2), (2, 1), (0, 0)]);
    assert!(close(summary.length, 2.25), "{summary:?}");
}

/// The rows of a synthetic match with the pentanomial counts `counts`: the pairs in the order LL,
/// LD, DD or WL by turns, WD and WW, each two games of one round with White first, and one more
/// round of a single won game. Game `n`, from 0, has `60 + 10 · (n mod 7)` plies, half of them
/// moves of `a`, `n mod 3` sacrifices and `3 · (n mod 5)` attackers; the last game 80 plies, 40
/// moves, 1 sacrifice and 6 attackers.
fn synthetic(counts: [u32; 5]) -> Vec<GameRow> {
    let mut rows = Vec::new();
    let mut pair = 0;
    for (kind, &count) in counts.iter().enumerate() {
        for _ in 0..count {
            let outcomes = match kind {
                0 => [Outcome::Loss, Outcome::Loss],
                1 => [Outcome::Loss, Outcome::Draw],
                2 if pair % 2 == 0 => [Outcome::Draw, Outcome::Draw],
                2 => [Outcome::Win, Outcome::Loss],
                3 => [Outcome::Win, Outcome::Draw],
                _ => [Outcome::Win, Outcome::Win],
            };
            for (index, outcome) in (0..).zip(outcomes) {
                let n = 2 * pair + index;
                let plies = 60 + (n % 7) * 10;
                rows.push(synthetic_row(
                    pair + 1,
                    index == 0,
                    outcome,
                    game(plies, plies / 2, n % 3, (n % 5) * 3),
                ));
            }
            pair += 1;
        }
    }
    rows.push(synthetic_row(
        pair + 1,
        true,
        Outcome::Win,
        game(80, 40, 1, 6),
    ));
    rows
}

/// A row of the synthetic match of round `round`.
fn synthetic_row(round: u32, white: bool, outcome: Outcome, counts: Counts) -> GameRow {
    GameRow {
        match_name: "a-vs-b".to_owned(),
        configuration: "a".to_owned(),
        opponent: "b".to_owned(),
        round,
        color: if white { Color::White } else { Color::Black },
        outcome,
        counts,
    }
}

/// The statistics of the synthetic match `counts`, read back from its `games.csv`.
fn synthetic_stats(counts: [u32; 5]) -> MatchStats {
    let rows = synthetic(counts);
    let read = parse_games_csv(&games_csv(&rows)).unwrap_or_else(|e| panic!("{e:#}"));
    assert_eq!(read, rows);
    match_stats("a-vs-b", &read.iter().collect::<Vec<_>>()).unwrap_or_else(|e| panic!("{e:#}"))
}

/// A match of 1000 pairs, LL 50, LD 150, DD or WL 500, WD 200 and WW 100, and one round of a
/// single game: the score is 537.5 / 1000, and every interval is the one the formulas of ADR 0063
/// give, worked out apart from this code.
#[test]
fn synthetic_large_match() {
    let stats = synthetic_stats([50, 150, 500, 200, 100]);
    assert_eq!(
        (stats.pentanomial, stats.left_out),
        ([50, 150, 500, 200, 100], 1)
    );
    assert_eq!(stats.record, [651, 850, 500]);
    let expected = [
        (stats.score, [0.5375, 0.522_577_107, 0.552_422_893]),
        (stats.elo, [26.106_692_605, 15.698_855_730, 36.561_521_580]),
        (
            stats.sacrifice_rate,
            [0.022_218_519, 0.021_394_560, 0.023_042_478],
        ),
        (
            stats.king_pressure,
            [0.133_377_770, 0.129_048_279, 0.137_707_262],
        ),
        (
            stats.decisiveness,
            [0.575_212_394, 0.553_548_271, 0.596_876_517],
        ),
        (
            stats.length,
            [89.970_014_993, 89.093_915_491, 90.846_114_494],
        ),
    ];
    for (actual, expected) in expected {
        assert!(interval_is(actual, expected), "{actual:?} {expected:?}");
    }
}

/// A match of 30 pairs, LL 3, LD 7, DD or WL 10, WD 6 and WW 4, whose Elo interval crosses zero.
#[test]
fn synthetic_small_match() {
    let stats = synthetic_stats([3, 7, 10, 6, 4]);
    assert_eq!(stats.record, [20, 23, 18]);
    let expected = [
        (stats.score, [0.508_333_333, 0.403_791_493, 0.612_875_173]),
        (stats.elo, [5.791_129_347, -67.696_401_069, 79.808_402_018]),
        (
            stats.sacrifice_rate,
            [0.022_509_225, 0.017_701_301, 0.027_317_149],
        ),
        (
            stats.king_pressure,
            [0.135_055_351, 0.109_956_395, 0.160_154_306],
        ),
        (
            stats.decisiveness,
            [0.622_950_820, 0.500_318_109, 0.745_583_530],
        ),
        (
            stats.length,
            [88.852_459_016, 83.852_304_580, 93.852_613_453],
        ),
    ];
    for (actual, expected) in expected {
        assert!(interval_is(actual, expected), "{actual:?} {expected:?}");
    }
    let csv = stats_csv(&[stats]);
    assert!(
        csv.contains("\na-vs-b,a,b,30,1,3,7,10,6,4,0.508333,0.403791,0.612875,5.791129,"),
        "{csv}"
    );
}

/// Whether `interval` is `expected`, value, low and high, to the nine decimals the expected
/// values are given with.
fn interval_is(interval: Interval, expected: [f64; 3]) -> bool {
    let near = |actual: f64, expected: f64| (actual - expected).abs() < 1e-8;
    near(interval.value, expected[0])
        && near(interval.low, expected[1])
        && near(interval.high, expected[2])
}

/// A match won in every pair and one lost in every pair have the infinite Elo of their score.
#[test]
fn synthetic_sweeps() {
    let won = synthetic_stats([0, 0, 0, 0, 12]);
    assert_eq!(
        (won.score.value, won.score.low, won.score.high),
        (1.0, 1.0, 1.0)
    );
    assert_eq!(won.elo.value, f64::INFINITY);
    let lost = synthetic_stats([12, 0, 0, 0, 0]);
    assert_eq!(lost.elo.high, f64::NEG_INFINITY);
}
