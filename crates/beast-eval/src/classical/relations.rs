//! Test only: the signs of the terms and the relations between them on positions chosen for
//! each, under the default weights.

use beast_core::position::{All, Position};
use beast_core::types::{Color, Move, MoveList, Phase, Score, TaperedScore};

use super::tests::position;
use super::{ClassicalEval, EvalParams, EvalTrace, Term};

/// The score and the trace of `fen` under the default weights.
fn evaluate(fen: &str) -> (Score, EvalTrace) {
    ClassicalEval::default().evaluate_traced(&position(fen))
}

/// The position after the moves `ucis` from the starting position.
fn after(ucis: &[&str]) -> Position {
    let mut pos = Position::startpos();
    for uci in ucis {
        let mut moves = MoveList::new();
        pos.generate::<All>(&mut moves);
        let mv: Move = pos
            .parse_uci_move(uci)
            .unwrap_or_else(|error| panic!("{uci}: {error}"));
        assert!(moves.iter().any(|legal| legal == mv), "{uci}");
        pos.make_move(mv);
    }
    pos
}

/// Penalties are negative and bonuses are not, in both phases, and a passed pawn is worth more
/// the further it has gone.
#[test]
fn weights_have_their_signs() {
    let params = EvalParams::default();
    let non_negative = |score: TaperedScore| score.mg() >= 0 && score.eg() >= 0;
    let negative = |score: TaperedScore| score.mg() < 0 && score.eg() < 0;
    assert!(negative(params.pawns.isolated));
    assert!(negative(params.pawns.doubled));
    let bonuses = [
        params.tempo,
        params.material.bishop_pair,
        params.mobility.knight,
        params.mobility.bishop,
        params.mobility.rook,
        params.mobility.queen,
        params.king_safety.knight,
        params.king_safety.bishop,
        params.king_safety.rook,
        params.king_safety.queen,
        params.king_safety.shield_first,
        params.king_safety.shield_second,
    ];
    assert!(bonuses.into_iter().all(non_negative), "{bonuses:?}");
    assert!(params.pawns.passed.into_iter().all(non_negative));
    assert!(
        params
            .pawns
            .passed
            .windows(2)
            .all(|w| w[0].eg() < w[1].eg())
    );
    assert!(params.king_safety.shield_first.mg() > params.king_safety.shield_second.mg());
}

/// A lone extra piece wins for its side, whichever side is to move, and a heavier piece wins by
/// more.
#[test]
fn extra_material_wins() {
    let mut previous = Score::cp(0);
    for piece in ['P', 'N', 'R', 'Q'] {
        let (white, _) = evaluate(&format!("4k3/8/8/8/8/8/{piece}7/4K3 w - - 0 1"));
        let (black, _) = evaluate(&format!("4k3/8/8/8/8/8/{piece}7/4K3 b - - 0 1"));
        assert!(white > previous, "{piece}: {white:?} after {previous:?}");
        assert!(black < Score::cp(0), "{piece}: {black:?}");
        previous = white;
    }
}

/// A passed pawn on the seventh rank is worth more than one on the third, through both its
/// table value and its bonus.
#[test]
fn advanced_passed_pawn_is_worth_more() {
    let (far, far_trace) = evaluate("4k3/P7/8/8/8/8/8/4K3 w - - 0 1");
    let (near, near_trace) = evaluate("4k3/8/8/8/8/P7/8/4K3 w - - 0 1");
    assert!(far > near, "{far:?} {near:?}");
    let passed = |trace: &EvalTrace| trace.get(Term::PassedPawns, Color::White);
    assert!(passed(&far_trace).eg() > passed(&near_trace).eg());
}

/// Pawns in front of the king score a shield, pawns pushed away from it do not, and the
/// shield and the attack on the king fade out by the endgame.
#[test]
fn king_shield_and_attack() {
    let sheltered = "r5k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1";
    let exposed = "r5k1/5ppp/8/8/5PPP/8/8/R5K1 w - - 0 1";
    let (sheltered_score, sheltered) = evaluate(sheltered);
    let (exposed_score, exposed) = evaluate(exposed);
    let shield = |trace: &EvalTrace| trace.get(Term::PawnShield, Color::White);
    assert!(shield(&sheltered).mg() > 0);
    assert_eq!(shield(&exposed), TaperedScore::ZERO);
    assert!(sheltered_score > exposed_score);
    let (_, attacked) = evaluate("4k3/8/8/7Q/2B5/8/8/4K3 b - - 0 1");
    for term in [Term::PawnShield, Term::KingAttack] {
        for trace in [&sheltered, &attacked] {
            for color in [Color::White, Color::Black] {
                assert_eq!(trace.get(term, color).taper(Phase::ENDGAME), 0);
            }
        }
    }
    assert!(attacked.get(Term::KingAttack, Color::White).mg() > 0);
    assert_eq!(
        attacked.get(Term::KingAttack, Color::Black),
        TaperedScore::ZERO
    );
}

/// Opening lines for the pieces raises the mobility of their side above the starting position
/// and above the side that has not moved yet.
#[test]
fn development_raises_mobility() {
    let eval = ClassicalEval::default();
    let mobility = |pos: &Position, color| eval.evaluate_traced(pos).1.get(Term::Mobility, color);
    let start = Position::startpos();
    let opened = after(&["e2e4", "a7a6", "g1f3", "a6a5"]);
    let white = mobility(&opened, Color::White);
    assert!(white.mg() > mobility(&start, Color::White).mg());
    assert!(white.mg() > mobility(&opened, Color::Black).mg());
}

/// Isolated and doubled pawns cost their side: the trace of a broken structure is below the
/// trace of a sound one with the same pawns on the same ranks.
#[test]
fn broken_pawns_cost() {
    let (_, sound) = evaluate("4k3/8/8/8/8/8/2PPP3/4K3 w - - 0 1");
    let (_, isolated) = evaluate("4k3/8/8/8/8/8/P1P1P3/4K3 w - - 0 1");
    let (_, doubled) = evaluate("4k3/8/8/8/8/4P3/3PP3/4K3 w - - 0 1");
    let term = |trace: &EvalTrace, term| trace.get(term, Color::White);
    assert_eq!(term(&sound, Term::IsolatedPawns), TaperedScore::ZERO);
    assert_eq!(term(&sound, Term::DoubledPawns), TaperedScore::ZERO);
    assert!(term(&isolated, Term::IsolatedPawns).eg() < 0);
    assert!(term(&doubled, Term::DoubledPawns).eg() < 0);
    assert_eq!(term(&doubled, Term::IsolatedPawns), TaperedScore::ZERO);
}
