//! [`EvalTrace`]: the contribution of every [`Term`] for each color, from which the score is
//! computed (ADR 0033).

use beast_core::types::{Color, Phase, Score, TaperedScore};

/// A term of the classical evaluation.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Term {
    /// The piece values and the bishop pair.
    Material,
    /// The piece-square tables.
    Psqt,
    /// The safe squares of knights, bishops, rooks and queens.
    Mobility,
    /// The penalty for isolated pawns.
    IsolatedPawns,
    /// The penalty for doubled pawns.
    DoubledPawns,
    /// The bonus for passed pawns.
    PassedPawns,
    /// The attack on the enemy king zone, counted for the attacking side.
    KingAttack,
    /// The pawn shield in front of the own king.
    PawnShield,
    /// The knights and bishops off their start squares.
    Development,
    /// The files at and next to the enemy king without an own pawn.
    OpenLines,
    /// The own pawns advancing on those files.
    PawnStorm,
    /// The number of pieces attacking the enemy king zone.
    Attackers,
    /// The bonus for the side to move.
    Tempo,
}

impl Term {
    /// Every term, in the order of the discriminants.
    pub const ALL: [Self; 13] = [
        Self::Material,
        Self::Psqt,
        Self::Mobility,
        Self::IsolatedPawns,
        Self::DoubledPawns,
        Self::PassedPawns,
        Self::KingAttack,
        Self::PawnShield,
        Self::Development,
        Self::OpenLines,
        Self::PawnStorm,
        Self::Attackers,
        Self::Tempo,
    ];
}

/// The contribution of every term for each color, before the blend by phase.
///
/// The score of the evaluation is [`EvalTrace::score`], so the trace and the score cannot
/// disagree.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct EvalTrace {
    /// The contribution of each term, indexed by term and color.
    scores: [[TaperedScore; 2]; Term::ALL.len()],
}

impl EvalTrace {
    /// The contribution of `term` for `color`.
    #[must_use]
    pub const fn get(&self, term: Term, color: Color) -> TaperedScore {
        self.scores[term as usize][color as usize]
    }

    /// Every term and color with its contribution, terms in the order of [`Term::ALL`] and White
    /// first.
    pub fn iter(&self) -> impl Iterator<Item = (Term, Color, TaperedScore)> + '_ {
        Term::ALL.into_iter().flat_map(move |term| {
            [Color::White, Color::Black]
                .into_iter()
                .map(move |color| (term, color, self.get(term, color)))
        })
    }

    /// The contributions of White minus those of Black.
    #[must_use]
    pub fn total(&self) -> TaperedScore {
        self.iter()
            .map(|(_, color, score)| match color {
                Color::White => score,
                Color::Black => -score,
            })
            .sum()
    }

    /// The score from the perspective of `side_to_move`: [`EvalTrace::total`] blended at `phase`,
    /// negated when Black is to move.
    #[must_use]
    pub fn score(&self, side_to_move: Color, phase: Phase) -> Score {
        let white = self.total().taper(phase);
        Score::cp(match side_to_move {
            Color::White => white,
            Color::Black => -white,
        })
    }

    /// Adds `score` to the contribution of `term` for `color`.
    pub(super) fn add(&mut self, term: Term, color: Color, score: TaperedScore) {
        self.scores[term as usize][color as usize] += score;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The discriminants of the terms are their positions in `Term::ALL`.
    #[test]
    fn terms_index_the_trace() {
        for (index, term) in Term::ALL.into_iter().enumerate() {
            assert_eq!(term as usize, index);
        }
    }

    /// Contributions add up per term and color, and the total is White minus Black.
    #[test]
    fn contributions_add_up() {
        let mut trace = EvalTrace::default();
        assert_eq!(trace.total(), TaperedScore::ZERO);
        trace.add(Term::Material, Color::White, TaperedScore::new(100, 200));
        trace.add(Term::Material, Color::White, TaperedScore::new(1, 2));
        trace.add(Term::Psqt, Color::Black, TaperedScore::new(30, -40));
        trace.add(Term::Tempo, Color::Black, TaperedScore::new(5, 5));
        assert_eq!(
            trace.get(Term::Material, Color::White),
            TaperedScore::new(101, 202)
        );
        assert_eq!(trace.get(Term::Material, Color::Black), TaperedScore::ZERO);
        assert_eq!(trace.total(), TaperedScore::new(66, 237));
        let listed: Vec<_> = trace.iter().map(|(term, color, _)| (term, color)).collect();
        assert_eq!(listed.len(), 2 * Term::ALL.len());
        assert_eq!(listed[0], (Term::Material, Color::White));
        assert_eq!(listed[3], (Term::Psqt, Color::Black));
    }

    /// The score is the total blended by phase, from the side to move.
    #[test]
    fn score_is_from_the_side_to_move() {
        let mut trace = EvalTrace::default();
        trace.add(Term::Material, Color::White, TaperedScore::new(100, 40));
        let half = Phase::new(12).unwrap_or(Phase::MIDGAME);
        assert_eq!(trace.score(Color::White, Phase::MIDGAME), Score::cp(100));
        assert_eq!(trace.score(Color::White, Phase::ENDGAME), Score::cp(40));
        assert_eq!(trace.score(Color::White, half), Score::cp(70));
        assert_eq!(trace.score(Color::Black, half), Score::cp(-70));
    }
}
