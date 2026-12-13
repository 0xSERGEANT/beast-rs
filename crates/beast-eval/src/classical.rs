//! [`ClassicalEval`], the classical tapered evaluation (ADR 0011): the terms of ADR 0033 and the
//! initiative terms of ADR 0055 for each color under the weights of an [`EvalParams`], blended by
//! the game phase.

mod initiative;
mod king_safety;
mod material;
mod mobility;
mod params;
mod pawns;
mod psqt;
#[cfg(test)]
mod relations;
#[cfg(test)]
mod symmetry;
mod trace;

use beast_core::position::Position;
use beast_core::types::{Color, PieceKind, Score, Square, SquareSet, TaperedScore};

use crate::Evaluator;

pub use params::{
    AttackWeights, EvalParams, InitiativeParams, KingSafetyParams, MaterialParams, MobilityParams,
    ParamsError, PawnParams, PsqtParams, SquareTable,
};
pub use trace::{EvalTrace, Term};

/// Every piece kind, for the terms that look at each.
const PIECE_KINDS: [PieceKind; 6] = [
    PieceKind::Pawn,
    PieceKind::Knight,
    PieceKind::Bishop,
    PieceKind::Rook,
    PieceKind::Queen,
    PieceKind::King,
];

/// The set of the one square `sq`.
fn square_set(sq: Square) -> SquareSet {
    SquareSet::file(sq.file()) & SquareSet::rank(sq.rank())
}

/// The classical evaluation: every term for each color under the weights of an [`EvalParams`],
/// blended by the game phase, from scratch for every position (ADR 0008).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ClassicalEval {
    /// The weights of every term.
    params: EvalParams,
    /// The side whose attack on the enemy king takes the own attack weights; `None` for the
    /// symmetric evaluation (ADR 0057).
    own_side: Option<Color>,
}

impl ClassicalEval {
    /// An evaluation with the weights `params`, without an own side.
    #[must_use]
    pub const fn new(params: EvalParams) -> Self {
        Self {
            params,
            own_side: None,
        }
    }

    /// The weights of the evaluation.
    #[must_use]
    pub const fn params(&self) -> &EvalParams {
        &self.params
    }

    /// The side whose attack takes the own attack weights, if any.
    #[must_use]
    pub const fn own_side(&self) -> Option<Color> {
        self.own_side
    }

    /// Makes the attack of `side` on the enemy king zone take
    /// [`KingSafetyParams::own_attack`]; the attack of the other side, and every attack with
    /// `None`, takes the attack weights (ADR 0057).
    pub const fn set_own_side(&mut self, side: Option<Color>) {
        self.own_side = side;
    }

    /// The attack weights of `color`: the own attack weights for the own side, the attack weights
    /// for any other.
    fn attack_weights(&self, color: Color) -> AttackWeights {
        let king_safety = &self.params.king_safety;
        if self.own_side == Some(color) {
            king_safety.own_attack
        } else {
            king_safety.attack()
        }
    }

    /// The score of `pos` from the side to move, and the contribution of every term to it.
    #[must_use]
    pub fn evaluate_traced(&self, pos: &Position) -> (Score, EvalTrace) {
        let mut trace = EvalTrace::default();
        for color in [Color::White, Color::Black] {
            for term in Term::ALL {
                trace.add(term, color, self.term(pos, term, color));
            }
        }
        (trace.score(pos.side_to_move(), pos.game_phase()), trace)
    }

    /// The contribution of `term` for `color` in `pos`. The tempo goes to the side to move only.
    fn term(&self, pos: &Position, term: Term, color: Color) -> TaperedScore {
        let params = &self.params;
        match term {
            Term::Material => material::material(pos, &params.material, color),
            Term::Psqt => psqt::placement(pos, &params.psqt, color),
            Term::Mobility => mobility::mobility(pos, &params.mobility, color),
            Term::IsolatedPawns => pawns::isolated(pos, &params.pawns, color),
            Term::DoubledPawns => pawns::doubled(pos, &params.pawns, color),
            Term::PassedPawns => pawns::passed(pos, &params.pawns, color),
            Term::KingAttack => king_safety::king_attack(pos, &self.attack_weights(color), color),
            Term::PawnShield => king_safety::pawn_shield(pos, &params.king_safety, color),
            Term::Development => initiative::development(pos, &params.initiative, color),
            Term::OpenLines => initiative::open_lines(pos, &params.initiative, color),
            Term::PawnStorm => initiative::pawn_storm(pos, &params.initiative, color),
            Term::Attackers => initiative::attackers(pos, &params.initiative, color),
            Term::Tempo if color == pos.side_to_move() => params.tempo,
            Term::Tempo => TaperedScore::ZERO,
        }
    }
}

/// The score of [`ClassicalEval::evaluate_traced`].
impl Evaluator for ClassicalEval {
    fn evaluate(&mut self, pos: &Position) -> Score {
        self.evaluate_traced(pos).0
    }
}

#[cfg(test)]
pub(crate) mod tests {
    //! The helpers of every term's tests, and the tests of the sum.

    use beast_core::types::{File, Phase, Rank};

    use super::*;

    /// The position of `fen`, which the test knows to be valid.
    pub(crate) fn position(fen: &str) -> Position {
        Position::from_fen(fen).unwrap_or_else(|error| panic!("{fen}: {error}"))
    }

    /// The square named `name`, such as `e4`.
    pub(crate) fn sq(name: &str) -> Square {
        let &[file, rank] = name.as_bytes() else {
            panic!("{name} is not a square name");
        };
        let file = file.checked_sub(b'a').and_then(File::from_index);
        let rank = rank.checked_sub(b'1').and_then(Rank::from_index);
        let (Some(file), Some(rank)) = (file, rank) else {
            panic!("{name} is not a square name");
        };
        Square::from_coords(file, rank)
    }

    /// The default weights with distinct initiative weights other than 0 and own attack weights
    /// above the attack weights, so that every term counts.
    pub(crate) fn initiative() -> EvalParams {
        let defaults = EvalParams::default();
        EvalParams {
            initiative: InitiativeParams {
                development: TaperedScore::new(7, 3),
                open_lines: TaperedScore::new(11, 2),
                pawn_storm: TaperedScore::new(5, 1),
                attackers: [-4, 9, 23, 41, 60].map(|mg| TaperedScore::new(mg, mg / 4)),
            },
            king_safety: KingSafetyParams {
                own_attack: AttackWeights {
                    knight: TaperedScore::new(16, 1),
                    bishop: TaperedScore::new(10, 1),
                    rook: TaperedScore::new(12, 1),
                    queen: TaperedScore::new(20, 1),
                },
                ..defaults.king_safety
            },
            ..defaults
        }
    }

    /// The set of the squares named in `names`.
    pub(crate) fn set(names: &[&str]) -> SquareSet {
        names
            .iter()
            .fold(SquareSet::EMPTY, |set, name| set | square_set(sq(name)))
    }

    /// Every term of the trace is the term computed on its own, for each color.
    #[test]
    fn trace_holds_every_term() {
        let eval = ClassicalEval::new(initiative());
        let pos = position("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
        let (_, trace) = eval.evaluate_traced(&pos);
        let params = eval.params();
        for color in [Color::White, Color::Black] {
            let expected = [
                (
                    Term::Material,
                    material::material(&pos, &params.material, color),
                ),
                (Term::Psqt, psqt::placement(&pos, &params.psqt, color)),
                (
                    Term::Mobility,
                    mobility::mobility(&pos, &params.mobility, color),
                ),
                (
                    Term::IsolatedPawns,
                    pawns::isolated(&pos, &params.pawns, color),
                ),
                (
                    Term::DoubledPawns,
                    pawns::doubled(&pos, &params.pawns, color),
                ),
                (Term::PassedPawns, pawns::passed(&pos, &params.pawns, color)),
                (
                    Term::KingAttack,
                    king_safety::king_attack(&pos, &params.king_safety.attack(), color),
                ),
                (
                    Term::PawnShield,
                    king_safety::pawn_shield(&pos, &params.king_safety, color),
                ),
                (
                    Term::Development,
                    initiative::development(&pos, &params.initiative, color),
                ),
                (
                    Term::OpenLines,
                    initiative::open_lines(&pos, &params.initiative, color),
                ),
                (
                    Term::PawnStorm,
                    initiative::pawn_storm(&pos, &params.initiative, color),
                ),
                (
                    Term::Attackers,
                    initiative::attackers(&pos, &params.initiative, color),
                ),
            ];
            for (term, score) in expected {
                assert_eq!(trace.get(term, color), score, "{term:?} {color:?}");
            }
        }
        assert_ne!(trace.get(Term::Mobility, Color::White), TaperedScore::ZERO);
        assert_ne!(
            trace.get(Term::KingAttack, Color::Black),
            TaperedScore::ZERO
        );
        for term in [Term::Development, Term::Attackers] {
            for color in [Color::White, Color::Black] {
                assert_ne!(trace.get(term, color), TaperedScore::ZERO, "{term:?}");
            }
        }
    }

    /// The own side weighs its attack with the own attack weights; the attack of the other side
    /// and every other term are those of the symmetric evaluation.
    #[test]
    fn own_side_weighs_only_its_attack() {
        let pos = position("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
        let params = initiative();
        let mut eval = ClassicalEval::new(params.clone());
        assert_eq!(eval.own_side(), None);
        let (_, symmetric) = eval.evaluate_traced(&pos);
        for side in [Color::White, Color::Black] {
            eval.set_own_side(Some(side));
            assert_eq!(eval.own_side(), Some(side));
            let (score, trace) = eval.evaluate_traced(&pos);
            let own = king_safety::king_attack(&pos, &params.king_safety.own_attack, side);
            assert_eq!(trace.get(Term::KingAttack, side), own);
            assert_ne!(own, symmetric.get(Term::KingAttack, side));
            for (term, color, contribution) in trace.iter() {
                if (term, color) != (Term::KingAttack, side) {
                    assert_eq!(
                        contribution,
                        symmetric.get(term, color),
                        "{term:?} {color:?}"
                    );
                }
            }
            assert_eq!(score, trace.score(pos.side_to_move(), pos.game_phase()));
        }
        eval.set_own_side(None);
        assert_eq!(eval.evaluate_traced(&pos).1, symmetric);
    }

    /// With the default weights, where the own attack weights are the attack weights, an own
    /// side changes nothing.
    #[test]
    fn equal_own_weights_change_nothing() {
        let mut eval = ClassicalEval::default();
        let pos = position("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
        let symmetric = eval.evaluate_traced(&pos);
        for side in [Color::White, Color::Black] {
            eval.set_own_side(Some(side));
            assert_eq!(eval.evaluate_traced(&pos), symmetric, "{side:?}");
        }
    }

    /// The starting position is equal for both sides, so its score is the tempo at full phase,
    /// whichever side is to move.
    #[test]
    fn start_is_the_tempo() {
        let eval = ClassicalEval::default();
        let tempo = eval.params().tempo.taper(Phase::MIDGAME);
        for fen in [
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQkq - 0 1",
        ] {
            let (score, trace) = eval.evaluate_traced(&position(fen));
            assert_eq!(score, Score::cp(tempo), "{fen}");
            assert_eq!(trace.total().taper(Phase::MIDGAME).abs(), tempo, "{fen}");
        }
    }

    /// The tempo goes to the side to move and to no term of the other side.
    #[test]
    fn tempo_goes_to_the_side_to_move() {
        let eval = ClassicalEval::default();
        for (fen, mover) in [
            ("4k3/8/8/8/8/8/8/4K3 w - - 0 1", Color::White),
            ("4k3/8/8/8/8/8/8/4K3 b - - 0 1", Color::Black),
        ] {
            let (_, trace) = eval.evaluate_traced(&position(fen));
            assert_eq!(trace.get(Term::Tempo, mover), eval.params().tempo);
            assert_eq!(trace.get(Term::Tempo, !mover), TaperedScore::ZERO);
        }
    }

    /// An extra queen is good for its side whichever side is to move, and the score is the
    /// trace blended at the phase of the position.
    #[test]
    fn score_is_from_the_side_to_move() {
        let eval = ClassicalEval::default();
        let white = position("4k3/8/8/8/8/8/8/3QK3 w - - 0 1");
        let black = position("4k3/8/8/8/8/8/8/3QK3 b - - 0 1");
        let (white_score, white_trace) = eval.evaluate_traced(&white);
        let (black_score, black_trace) = eval.evaluate_traced(&black);
        assert!(white_score > Score::cp(800), "{white_score:?}");
        assert!(black_score < Score::cp(-800), "{black_score:?}");
        let phase = white.game_phase();
        assert_eq!(phase.value(), 4);
        assert_eq!(white_score, white_trace.score(Color::White, phase));
        assert_eq!(black_score, black_trace.score(Color::Black, phase));
        assert_eq!(
            white_trace.get(Term::Material, Color::White),
            eval.params().material.queen
        );
    }

    /// The trait gives the score of the traced evaluation, and the weights are the ones given.
    #[test]
    fn trait_is_the_traced_score() {
        let params = EvalParams {
            tempo: TaperedScore::new(40, 40),
            ..EvalParams::default()
        };
        let mut eval = ClassicalEval::new(params.clone());
        assert_eq!(eval.params(), &params);
        for fen in [
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        ] {
            let pos = position(fen);
            assert_eq!(eval.evaluate(&pos), eval.evaluate_traced(&pos).0, "{fen}");
        }
    }
}
