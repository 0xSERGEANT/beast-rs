//! [`StylePolicy`], the [`SearchPolicy`] of a [`StyleProfile`]: each search parameter of the
//! profile changes its one decision, for the moves that hit the king zone of the opponent
//! (design doc, section 10).

use beast_core::types::{Color, Depth, Score};
use beast_search::{MoveFacts, SearchPolicy};

use crate::StyleProfile;

/// The search decisions of a profile. With [`StyleProfile::NEUTRAL`] every decision is that of
/// `ClassicalPolicy`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct StylePolicy {
    /// The profile whose search parameters decide.
    profile: StyleProfile,
}

impl StylePolicy {
    /// The policy of `profile`.
    #[must_use]
    pub const fn new(profile: StyleProfile) -> Self {
        Self { profile }
    }

    /// The profile of the policy.
    #[must_use]
    pub const fn profile(&self) -> &StyleProfile {
        &self.profile
    }
}

/// `sacrifice_see_margin`, `king_threat_no_futility`, `king_threat_lmr_relief` and `contempt`, each
/// in its one decision; null-move pruning stays at its default.
impl SearchPolicy for StylePolicy {
    /// `-sacrifice_see_margin` for a capture that hits the king zone, 0 for any other.
    fn qsearch_see_threshold(&self, facts: &MoveFacts) -> i32 {
        if facts.hits_king_zone {
            self.profile.sacrifice_see_margin.saturating_neg()
        } else {
            0
        }
    }

    /// `-contempt` for the engine's own side, the side to move at the root.
    fn draw_score(&self, us: Color) -> Score {
        let _ = us;
        Score::cp(self.profile.contempt.saturating_neg())
    }

    /// `false` for a move that hits the king zone when `king_threat_no_futility` is set.
    fn allow_futility(&self, facts: &MoveFacts, depth: Depth) -> bool {
        let _ = depth;
        !(self.profile.king_threat_no_futility && facts.hits_king_zone)
    }

    /// `-king_threat_lmr_relief` for a move that hits the king zone, 0 for any other.
    fn lmr_adjustment(&self, facts: &MoveFacts, depth: Depth) -> i32 {
        let _ = depth;
        if facts.hits_king_zone {
            self.profile.king_threat_lmr_relief.saturating_neg()
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use beast_search::ClassicalPolicy;

    use super::*;
    use crate::Component;

    /// Every combination of the four facts.
    fn every_facts() -> impl Iterator<Item = MoveFacts> {
        (0_u8..16).map(|bits| MoveFacts {
            is_capture: bits & 1 != 0,
            gives_check: bits & 2 != 0,
            see_non_negative: bits & 4 != 0,
            hits_king_zone: bits & 8 != 0,
        })
    }

    /// Depths from a leaf to deep in the tree.
    fn depths() -> impl Iterator<Item = Depth> {
        [0, 1, 2, 3, 6, 20, 63].into_iter().map(Depth::new)
    }

    /// The move decisions of `policy` for every combination of facts and every depth of
    /// [`depths`]: the SEE threshold, futility, the reduction adjustment and null-move pruning.
    fn decisions(policy: &impl SearchPolicy) -> Vec<(MoveFacts, Depth, [i32; 4])> {
        every_facts()
            .flat_map(|facts| depths().map(move |depth| (facts, depth)))
            .map(|(facts, depth)| {
                (
                    facts,
                    depth,
                    [
                        policy.qsearch_see_threshold(&facts),
                        i32::from(policy.allow_futility(&facts, depth)),
                        policy.lmr_adjustment(&facts, depth),
                        i32::from(policy.allow_null_move(depth)),
                    ],
                )
            })
            .collect()
    }

    /// The move decisions of `ClassicalPolicy`.
    fn classical() -> Vec<(MoveFacts, Depth, [i32; 4])> {
        decisions(&ClassicalPolicy)
    }

    /// The neutral profile decides as the classical engine on every move, depth and side.
    #[test]
    fn neutral_is_classical() {
        let neutral = StylePolicy::new(StyleProfile::NEUTRAL);
        assert_eq!(neutral.profile(), &StyleProfile::NEUTRAL);
        assert_eq!(decisions(&neutral), classical());
        for color in [Color::White, Color::Black] {
            assert_eq!(neutral.draw_score(color), ClassicalPolicy.draw_score(color));
        }
    }

    /// The evaluation parameters change no search decision.
    #[test]
    fn evaluation_parameters_leave_the_search() {
        for component in [Component::InitiativeWeight, Component::KingAttackScale] {
            let policy = StylePolicy::new(StyleProfile::only(component, 1.0));
            assert_eq!(decisions(&policy), classical(), "{component:?}");
            assert_eq!(policy.draw_score(Color::White), Score::DRAW);
        }
    }

    /// Each search parameter changes its one decision, and only for the moves that hit the
    /// king zone.
    #[test]
    fn each_parameter_changes_its_decision() {
        let cases = [
            (Component::SacrificeSeeMargin, 0, [-200, 1, 0, 1]),
            (Component::KingThreatNoFutility, 1, [0, 0, 0, 1]),
            (Component::KingThreatLmrRelief, 2, [0, 1, -2, 1]),
        ];
        for (component, index, threat) in cases {
            let policy = StylePolicy::new(StyleProfile::only(component, 1.0));
            for ((facts, depth, styled), (_, _, plain)) in
                decisions(&policy).into_iter().zip(classical())
            {
                if facts.hits_king_zone {
                    assert_eq!(styled, threat, "{component:?} {facts:?} {depth:?}");
                    assert_ne!(styled[index], plain[index]);
                } else {
                    assert_eq!(styled, plain, "{component:?} {facts:?} {depth:?}");
                }
            }
            assert_eq!(policy.draw_score(Color::Black), Score::DRAW);
        }
    }

    /// A contempt makes a draw worth less for the engine's side, whichever color it plays, and
    /// changes no move decision.
    #[test]
    fn contempt_lowers_the_draw() {
        let policy = StylePolicy::new(StyleProfile::only(Component::Contempt, 1.0));
        assert_eq!(decisions(&policy), classical());
        for color in [Color::White, Color::Black] {
            assert_eq!(policy.draw_score(color), Score::cp(-50));
        }
        let half = StylePolicy::new(StyleProfile::at_level(0.5));
        assert_eq!(half.draw_score(Color::White), Score::cp(-25));
        let negative = StylePolicy::new(StyleProfile {
            contempt: -10,
            ..StyleProfile::NEUTRAL
        });
        assert_eq!(negative.draw_score(Color::Black), Score::cp(10));
    }

    /// The whole axis: at `MAX` every search parameter acts at once on a move that hits the king
    /// zone, at its value of the level.
    #[test]
    fn levels_act_together() {
        let threat = MoveFacts {
            hits_king_zone: true,
            ..MoveFacts::default()
        };
        let depth = Depth::new(3);
        for (level, margin, futility, relief) in [
            (1.0, -200, false, -2),
            (0.5, -100, false, -1),
            (0.25, -50, true, -1),
        ] {
            let policy = StylePolicy::new(StyleProfile::at_level(level));
            assert_eq!(policy.qsearch_see_threshold(&threat), margin, "{level}");
            assert_eq!(policy.allow_futility(&threat, depth), futility, "{level}");
            assert_eq!(policy.lmr_adjustment(&threat, depth), relief, "{level}");
            assert!(policy.allow_null_move(depth));
        }
    }
}
