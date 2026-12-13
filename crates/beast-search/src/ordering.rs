//! The order of the moves of a node (ADR 0037): the transposition table move, good captures by
//! MVV-LVA, killer moves, quiet moves by history, and bad captures, each legal move once.

use std::cmp::Reverse;

use beast_core::position::{Captures, Position, Quiets};
use beast_core::types::{Move, MoveList, PieceKind};

use crate::tables::History;

/// Where a [`MovePicker`] is in the order of the stages.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Stage {
    /// The transposition table move is next.
    TableMove,
    /// The captures are not generated yet.
    GenerateCaptures,
    /// The captures that keep their material by SEE.
    GoodCaptures,
    /// The first killer move is next.
    FirstKiller,
    /// The second killer move is next.
    SecondKiller,
    /// The quiet moves are not generated yet.
    GenerateQuiets,
    /// The quiet moves by history.
    Quiets,
    /// The captures that lose material by SEE.
    BadCaptures,
    /// Every move is yielded.
    Done,
}

/// Yields the legal moves of a position in the order of ADR 0037, generating each stage only when
/// it is reached, so a cutoff on an early move saves the rest.
#[derive(Clone, Debug)]
pub(crate) struct MovePicker {
    /// The next stage.
    stage: Stage,
    /// The transposition table move, if it is legal.
    table: Option<Move>,
    /// The killer moves of the ply, the latest first.
    killers: [Option<Move>; 2],
    /// The moves of the current stage, best last so that `pop` yields them in order.
    moves: Vec<Move>,
    /// The captures that failed SEE, best last.
    bad: Vec<Move>,
}

impl MovePicker {
    /// A picker for the moves of `pos`, with the transposition table move `table` and the killer
    /// moves `killers` of the ply. Either may be any move: those that are not legal, or killers
    /// that are not quiet, are left out.
    pub(crate) fn new(pos: &Position, table: Option<Move>, killers: [Option<Move>; 2]) -> Self {
        Self {
            stage: Stage::TableMove,
            table: table.filter(|&mv| pos.is_legal(mv)),
            killers,
            moves: Vec::new(),
            bad: Vec::new(),
        }
    }

    /// The next move of `pos`, the position the picker was made for, with quiet moves ordered by
    /// `history`; `None` when every legal move has been yielded.
    pub(crate) fn next(&mut self, pos: &Position, history: &History) -> Option<Move> {
        loop {
            match self.stage {
                Stage::TableMove => {
                    self.stage = Stage::GenerateCaptures;
                    if self.table.is_some() {
                        return self.table;
                    }
                }
                Stage::GenerateCaptures => {
                    self.generate_captures(pos);
                    self.stage = Stage::GoodCaptures;
                }
                Stage::GoodCaptures => {
                    if let Some(mv) = self.moves.pop() {
                        return Some(mv);
                    }
                    self.stage = Stage::FirstKiller;
                }
                Stage::FirstKiller | Stage::SecondKiller => {
                    let index = usize::from(self.stage == Stage::SecondKiller);
                    self.stage = if index == 0 {
                        Stage::SecondKiller
                    } else {
                        Stage::GenerateQuiets
                    };
                    let killer = self.killers[index];
                    if let Some(mv) = killer.filter(|&mv| self.is_new_killer(pos, mv, index)) {
                        return Some(mv);
                    }
                }
                Stage::GenerateQuiets => {
                    self.generate_quiets(pos, history);
                    self.stage = Stage::Quiets;
                }
                Stage::Quiets => {
                    if let Some(mv) = self.moves.pop() {
                        return Some(mv);
                    }
                    self.stage = Stage::BadCaptures;
                }
                Stage::BadCaptures => {
                    if let Some(mv) = self.bad.pop() {
                        return Some(mv);
                    }
                    self.stage = Stage::Done;
                }
                Stage::Done => return None,
            }
        }
    }

    /// Whether the move that [`MovePicker::next`] last yielded came from the quiet stage, after the
    /// transposition table move, the good captures and the killer moves (ADR 0054).
    pub(crate) fn in_quiet_stage(&self) -> bool {
        self.stage == Stage::Quiets
    }

    /// Whether the killer `mv` at `index` is yielded: a legal quiet move that is neither the
    /// transposition table move nor, for the second, the first killer.
    fn is_new_killer(&self, pos: &Position, mv: Move, index: usize) -> bool {
        Some(mv) != self.table
            && (index == 0 || Some(mv) != self.killers[0])
            && pos.is_legal(mv)
            && !pos.is_capture_stage(mv)
    }

    /// Splits the captures but the transposition table move into the good and the bad, each best
    /// last by MVV-LVA.
    fn generate_captures(&mut self, pos: &Position) {
        let mut captures = MoveList::new();
        pos.generate::<Captures>(&mut captures);
        let mut scored: Vec<Move> = captures
            .iter()
            .filter(|&mv| Some(mv) != self.table)
            .collect();
        // A stable sort puts the best first and keeps the order of the generator among equals;
        // reversed, `pop` yields them in that order.
        scored.sort_by_key(|&mv| Reverse(mvv_lva(pos, mv)));
        scored.reverse();
        for mv in scored {
            if pos.see_ge(mv, 0) {
                self.moves.push(mv);
            } else {
                self.bad.push(mv);
            }
        }
    }

    /// The quiet moves but those already yielded, best last by history.
    fn generate_quiets(&mut self, pos: &Position, history: &History) {
        let mut quiets = MoveList::new();
        pos.generate::<Quiets>(&mut quiets);
        let us = pos.side_to_move();
        let yielded = [self.table, self.killers[0], self.killers[1]];
        self.moves = quiets
            .iter()
            .filter(|&mv| !yielded.contains(&Some(mv)))
            .collect();
        self.moves.sort_by_key(|&mv| Reverse(history.get(us, mv)));
        self.moves.reverse();
    }
}

/// The MVV-LVA key of the capture `mv`, larger first: the material gained, the captured piece and
/// a promoted one, then the lighter capturing piece.
pub(crate) fn mvv_lva(pos: &Position, mv: Move) -> (i32, Reverse<i32>) {
    let captured = pos.captured_piece(mv).map_or(0, PieceKind::value_hint);
    let promoted = mv.promotion().map_or(0, PieceKind::value_hint);
    let attacker = pos
        .piece_on(mv.from())
        .map_or(0, |piece| attacker_weight(piece.kind()));
    (captured + promoted, Reverse(attacker))
}

/// The weight of a capturing piece: its value, and the king the heaviest, since it can only take
/// what nothing defends.
const fn attacker_weight(kind: PieceKind) -> i32 {
    match kind {
        PieceKind::King => 10_000,
        _ => kind.value_hint(),
    }
}

#[cfg(test)]
mod tests {
    use beast_core::position::All;
    use beast_core::types::{Color, Depth, Square};

    use super::*;
    use crate::testing::position;

    /// The move of `uci` in `pos` if it is legal, else the plain move between its squares, as a
    /// table or killer move of another position may be.
    fn parse(pos: &Position, uci: &str) -> Move {
        pos.parse_uci_move(uci).unwrap_or_else(|_| {
            let bytes = uci.as_bytes();
            let square = |at: usize| {
                let index = (bytes[at + 1] - b'1') * 8 + (bytes[at] - b'a');
                Square::from_index(index).unwrap_or_else(|| panic!("{uci}"))
            };
            Move::new(square(0), square(2))
        })
    }

    /// The UCI form of every move the picker yields for `pos`.
    fn order(
        pos: &Position,
        table: Option<&str>,
        killers: [Option<&str>; 2],
        history: &History,
    ) -> Vec<String> {
        let table = table.map(|uci| parse(pos, uci));
        let killers = killers.map(|killer| killer.map(|uci| parse(pos, uci)));
        let mut picker = MovePicker::new(pos, table, killers);
        let mut moves = Vec::new();
        while let Some(mv) = picker.next(pos, history) {
            moves.push(mv.to_uci());
        }
        moves
    }

    /// Every legal move of `pos` once, sorted.
    fn legal(pos: &Position) -> Vec<String> {
        let mut moves = MoveList::new();
        pos.generate::<All>(&mut moves);
        let mut moves: Vec<String> = moves.iter().map(Move::to_uci).collect();
        moves.sort();
        moves
    }

    /// `moves`, sorted.
    fn sorted(moves: &[String]) -> Vec<String> {
        let mut moves = moves.to_vec();
        moves.sort();
        moves
    }

    /// The stages come in order: the table move, good captures by MVV-LVA, the killers, the quiet
    /// moves by history, and the bad captures; each legal move once.
    #[test]
    fn stages_in_order() {
        // White: the pawn on e4 and the knight on c3 can take the knight on d5, which the rook on
        // d7 defends, the knight also the free pawn on b5, and the queen the knight on d5, which
        // loses her for it (bad by SEE).
        let pos = position("3k4/3r4/8/1p1n4/4P3/2N5/8/3QK3 w - - 0 1");
        let mut history = History::new();
        history.reward(Color::White, parse(&pos, "e1f2"), Depth::new(10));
        let moves = order(&pos, Some("d1d2"), [Some("c3a4"), Some("e4d5")], &history);
        assert_eq!(moves[0], "d1d2", "the table move");
        // The knight on d5 is worth more than the pawn on b5, and the pawn takes it before the
        // knight does.
        assert_eq!(moves[1..4], ["e4d5", "c3d5", "c3b5"]);
        // The second killer is a capture, so it is not a killer.
        assert_eq!(moves[4], "c3a4", "the killer");
        assert_eq!(moves[5], "e1f2", "the best history");
        assert_eq!(
            moves.last().map(String::as_str),
            Some("d1d5"),
            "the bad capture last"
        );
        assert_eq!(sorted(&moves), legal(&pos));
    }

    /// Moves that are not legal, and killers that are the table move, a capture or the first
    /// killer again, are left out, and every legal move still comes once.
    #[test]
    fn filters_and_completeness() {
        let pos = position("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
        let history = History::new();
        let cases = [
            (None, [None, None]),
            (Some("a1a8"), [Some("a1a8"), Some("h1h8")]),
            (Some("e2a6"), [Some("e2a6"), Some("e5f7")]),
            (Some("e1g1"), [Some("e1g1"), Some("e1g1")]),
            (Some("a2a3"), [Some("e1c1"), Some("a2a3")]),
            (None, [Some("a2a4"), Some("a2a4")]),
        ];
        for (table, killers) in cases {
            let moves = order(&pos, table, killers, &history);
            assert_eq!(sorted(&moves), legal(&pos), "{table:?} {killers:?}");
        }
        // The table move is not legal, so a good capture comes first, and the castlings, legal
        // quiet killers, follow the good captures and come before the other quiet moves.
        let moves = order(&pos, Some("a1a8"), [Some("e1c1"), Some("e1g1")], &history);
        assert!(!moves.contains(&"a1a8".to_owned()));
        let castles = moves.iter().position(|mv| mv == "e1c1").unwrap_or(0);
        assert!(castles > 0, "{moves:?}");
        assert_eq!(moves[castles + 1], "e1g1");
        let capture = |uci: &String| pos.is_capture_stage(parse(&pos, uci));
        assert!(moves[..castles].iter().all(capture), "{moves:?}");
        assert!(!capture(&moves[castles + 2]), "{moves:?}");
    }

    /// In check every evasion comes once, and quiet moves follow the history.
    #[test]
    fn evasions_and_history() {
        // The bishop on b4 checks; the king steps aside, and the history puts f1 first.
        let pos = position("4k3/8/8/8/1b6/8/8/4K1N1 w - - 0 1");
        let mut history = History::new();
        history.reward(Color::White, parse(&pos, "e1f1"), Depth::new(3));
        let moves = order(&pos, None, [None, None], &history);
        assert_eq!(sorted(&moves), legal(&pos));
        assert_eq!(moves[0], "e1f1");
        let unfavored = order(&pos, None, [None, None], &History::new());
        assert_ne!(unfavored[0], "e1f1", "without history the order differs");
    }
}
