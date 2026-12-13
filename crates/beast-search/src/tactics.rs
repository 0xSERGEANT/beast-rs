//! Test only: forced mates and tactics found by the whole search, checked against an exhaustive
//! search for mates that uses nothing of the engine but the move generator.

use std::sync::atomic::AtomicBool;

use beast_core::position::{All, Position};
use beast_core::types::{Depth, Move, MoveList, Ply, Score};

use crate::testing::{MaterialEval, NoPruning, position};
use crate::{ClassicalPolicy, Limits, SearchPolicy, Searcher};

/// The legal moves of `pos`.
fn moves(pos: &Position) -> Vec<Move> {
    let mut moves = MoveList::new();
    pos.generate::<All>(&mut moves);
    moves.iter().collect()
}

/// Whether the side to move in `pos` mates in at most `n` moves against every defence, by trying
/// every line.
fn mates_within(pos: &mut Position, n: u32) -> bool {
    n > 0
        && moves(pos).into_iter().any(|mv| {
            pos.make_move(mv);
            let mates = every_reply_mated(pos, n - 1);
            pos.unmake_move();
            mates
        })
}

/// Whether the side to move in `pos` is mated now or, whatever it plays, within `n` more moves of
/// the other side.
fn every_reply_mated(pos: &mut Position, n: u32) -> bool {
    let replies = moves(pos);
    if replies.is_empty() {
        return pos.in_check();
    }
    replies.into_iter().all(|mv| {
        pos.make_move(mv);
        let mated = mates_within(pos, n);
        pos.unmake_move();
        mated
    })
}

/// The search of `fen` with the material evaluation to `depth`.
fn search(fen: &str, depth: i32) -> crate::SearchResult {
    search_with(fen, depth, ClassicalPolicy)
}

/// The search of `fen` with the material evaluation and `policy` to `depth`.
fn search_with<P: SearchPolicy>(fen: &str, depth: i32, policy: P) -> crate::SearchResult {
    let mut searcher = Searcher::new(MaterialEval, policy, 1);
    let limits = Limits {
        depth: Some(Depth::new(depth)),
        ..Limits::default()
    };
    searcher.search(
        &mut position(fen),
        &limits,
        &AtomicBool::new(false),
        &mut (),
    )
}

/// The search finds each forced mate at its exact distance, as the exhaustive search measures
/// it, and its best move keeps the mate within one move less: without pruning at the depth of the
/// mate, and with the classical policy, whose reductions search some mating lines shallower, at
/// most two plies deeper.
#[test]
fn mates_in_one_to_three() {
    let cases = [
        // The back rank: the rook mates at once.
        ("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 1),
        // The king first takes b6 from the black king, then the rook mates on h8.
        ("k7/8/2K5/8/8/8/8/7R w - - 0 1", 2),
        // The king needs one more step.
        ("k7/8/8/3K4/8/8/8/7R w - - 0 1", 3),
        // Black mates: the queen takes g1, which the knight guards.
        ("6k1/8/8/6q1/8/5n2/7P/7K b - - 0 1", 1),
    ];
    for (fen, n) in cases {
        let mut pos = position(fen);
        assert!(mates_within(&mut pos, n), "{fen}: no mate in {n}");
        assert!(!mates_within(&mut pos, n - 1), "{fen}: a mate in {}", n - 1);
        let plies = u16::try_from(2 * n - 1).unwrap_or(u16::MAX);
        let distance = Ply::new(plies).unwrap_or(Ply::MAX);
        let depth = i32::try_from(2 * n).unwrap_or(i32::MAX);
        let full = search_with(fen, depth, NoPruning);
        let classical = search(fen, depth + 2);
        for result in [full, classical] {
            assert_eq!(result.score, Score::mate_in(distance), "{fen}");
            let best = result.best.unwrap_or_else(|| panic!("{fen}: no best move"));
            pos.make_move(best);
            assert!(
                every_reply_mated(&mut pos, n - 1),
                "{fen}: {} lets go",
                best.to_uci()
            );
            pos.unmake_move();
        }
    }
}

/// The side that is mated sees it coming: its score is the mate against it at the distance of
/// the best defence.
#[test]
fn mated_side_sees_the_mate() {
    // The white rook mates next move whatever Black plays.
    let fen = "k7/8/1K6/8/8/8/8/7R b - - 0 1";
    let mut pos = position(fen);
    assert!(every_reply_mated(&mut pos, 1));
    let result = search(fen, 3);
    assert_eq!(
        result.score,
        -Score::mate_in(Ply::new(2).unwrap_or(Ply::MAX))
    );
}

/// Tactics that win material a few plies deep: a fork of the king and the queen, and the capture
/// of a piece that the pin keeps undefended.
#[test]
fn wins_material() {
    // The knight checks from c7 and takes the queen on a6 next; the pawns keep the material
    // sufficient after it.
    let fork = search("4k3/7p/q7/1N6/8/8/7P/4K3 w - - 0 1", 3);
    assert_eq!(fork.best.map(Move::to_uci).as_deref(), Some("b5c7"));
    assert!(fork.score >= Score::cp(250), "{fork:?}");
    // The bishop on b5 pins the knight on c6 to the king on e8, so the knight cannot take back
    // on d4: the search takes the knight with check and then the rook, or the rook first, and is
    // a rook and a knight up either way, from 400 to 1200 centipawns.
    let pin = search("4k3/8/2n5/1B6/3r4/8/8/3QK3 w - - 0 1", 3);
    let pv: Vec<String> = pin.pv.iter().map(|mv| mv.to_uci()).collect();
    assert!(pv.contains(&"d1d4".to_owned()), "{pv:?}");
    assert_eq!(pin.score, Score::cp(1_200), "{pv:?}");
}
