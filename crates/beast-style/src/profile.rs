//! [`StyleProfile`], the six parameters of a style, its TOML form, its levels between
//! [`StyleProfile::NEUTRAL`] and [`StyleProfile::MAX`], and the weights of the evaluation it gives
//! (ADR 0056, ADR 0057, ADR 0058).

use std::error::Error;
use std::fmt;
use std::sync::LazyLock;

use beast_core::types::TaperedScore;
use beast_eval::{AttackWeights, EvalParams, InitiativeParams, KingSafetyParams};
use serde::{Deserialize, Serialize};

/// The reference initiative weights, `params/initiative.toml`: the weights at
/// `initiative_weight` 1.0 (ADR 0056).
const REFERENCE: &str = include_str!("../params/initiative.toml");

/// The reference initiative weights, parsed once.
static REFERENCE_WEIGHTS: LazyLock<InitiativeParams> = LazyLock::new(|| {
    // Invariant: the built-in file is valid, which the test `reference_weights_read_back`
    // checks.
    toml::from_str(REFERENCE).expect("params/initiative.toml holds valid weights")
});

/// The parameters of a style (design doc, section 10).
///
/// In TOML a profile is one table of the six keys; [`StyleProfile::from_toml`] requires every key
/// and refuses an unknown one, a number that is not finite, and a negative value where only
/// non-negative ones make sense (ADR 0058).
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleProfile {
    /// The multiplier of the reference initiative weights; 0.0 turns the initiative terms off.
    pub initiative_weight: f32,
    /// The multiplier of the attack weights of the engine's own side on the enemy king; 1.0 is
    /// the classical engine.
    pub king_attack_scale: f32,
    /// How far, in centipawns, the static exchange of a move that hits the king zone may lose
    /// before the quiescence search skips it.
    pub sacrifice_see_margin: i32,
    /// How many plies less late move reductions take from a move that hits the king zone.
    pub king_threat_lmr_relief: i32,
    /// Whether futility pruning keeps the moves that hit the king zone.
    pub king_threat_no_futility: bool,
    /// The penalty of a draw for the engine's own side, in centipawns.
    pub contempt: i32,
}

/// One parameter of a [`StyleProfile`], for [`StyleProfile::only`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Component {
    /// [`StyleProfile::initiative_weight`].
    InitiativeWeight,
    /// [`StyleProfile::king_attack_scale`].
    KingAttackScale,
    /// [`StyleProfile::sacrifice_see_margin`].
    SacrificeSeeMargin,
    /// [`StyleProfile::king_threat_lmr_relief`].
    KingThreatLmrRelief,
    /// [`StyleProfile::king_threat_no_futility`].
    KingThreatNoFutility,
    /// [`StyleProfile::contempt`].
    Contempt,
}

impl Component {
    /// Every parameter, in the order of the fields of [`StyleProfile`].
    pub const ALL: [Self; 6] = [
        Self::InitiativeWeight,
        Self::KingAttackScale,
        Self::SacrificeSeeMargin,
        Self::KingThreatLmrRelief,
        Self::KingThreatNoFutility,
        Self::Contempt,
    ];
}

impl StyleProfile {
    /// The classical engine: no initiative, the classical king attack, no sacrifices, no relief,
    /// futility for every move, and no contempt.
    pub const NEUTRAL: Self = Self {
        initiative_weight: 0.0,
        king_attack_scale: 1.0,
        sacrifice_see_margin: 0,
        king_threat_lmr_relief: 0,
        king_threat_no_futility: false,
        contempt: 0,
    };

    /// The most aggressive profile of the axis: the values of ADR 0058, kept by the calibration
    /// of ADR 0066 as the largest multiple of them whose Elo against level 0 is not below −100.
    pub const MAX: Self = Self {
        initiative_weight: 1.0,
        king_attack_scale: 2.0,
        sacrifice_see_margin: 200,
        king_threat_lmr_relief: 2,
        king_threat_no_futility: true,
        contempt: 50,
    };

    /// The profile at `level` of the way from [`StyleProfile::NEUTRAL`] to
    /// [`StyleProfile::MAX`]. The level is bounded to [0, 1], and a level that is not a number
    /// is 0. Each number moves linearly, integers rounded to the nearest with halves away from
    /// zero; each boolean is that of `MAX` from level 0.5 and that of `NEUTRAL` below it.
    #[must_use]
    pub fn at_level(level: f32) -> Self {
        let level = f64::from(if level.is_nan() {
            0.0
        } else {
            level.clamp(0.0, 1.0)
        });
        let (neutral, max) = (Self::NEUTRAL, Self::MAX);
        Self {
            initiative_weight: between(neutral.initiative_weight, max.initiative_weight, level),
            king_attack_scale: between(neutral.king_attack_scale, max.king_attack_scale, level),
            sacrifice_see_margin: rounded_between(
                neutral.sacrifice_see_margin,
                max.sacrifice_see_margin,
                level,
            ),
            king_threat_lmr_relief: rounded_between(
                neutral.king_threat_lmr_relief,
                max.king_threat_lmr_relief,
                level,
            ),
            king_threat_no_futility: if level >= 0.5 {
                max.king_threat_no_futility
            } else {
                neutral.king_threat_no_futility
            },
            contempt: rounded_between(neutral.contempt, max.contempt, level),
        }
    }

    /// [`StyleProfile::NEUTRAL`] with the one parameter `component` taken from
    /// [`StyleProfile::at_level`] of `level`, for ablation.
    #[must_use]
    pub fn only(component: Component, level: f32) -> Self {
        let leveled = Self::at_level(level);
        let mut profile = Self::NEUTRAL;
        match component {
            Component::InitiativeWeight => profile.initiative_weight = leveled.initiative_weight,
            Component::KingAttackScale => profile.king_attack_scale = leveled.king_attack_scale,
            Component::SacrificeSeeMargin => {
                profile.sacrifice_see_margin = leveled.sacrifice_see_margin;
            }
            Component::KingThreatLmrRelief => {
                profile.king_threat_lmr_relief = leveled.king_threat_lmr_relief;
            }
            Component::KingThreatNoFutility => {
                profile.king_threat_no_futility = leveled.king_threat_no_futility;
            }
            Component::Contempt => profile.contempt = leveled.contempt,
        }
        profile
    }

    /// `base` with the initiative weights replaced by the reference weights times
    /// `initiative_weight` (ADR 0056), and the own attack weights replaced by the attack weights
    /// of `base` times `king_attack_scale` (ADR 0057); each value is rounded to the nearest
    /// integer. The attack weights, the pawn shield and every other weight stay as they are, so
    /// [`StyleProfile::NEUTRAL`] returns the default weights unchanged.
    #[must_use]
    pub fn eval_params(&self, base: &EvalParams) -> EvalParams {
        let reference = &*REFERENCE_WEIGHTS;
        let weight = f64::from(self.initiative_weight);
        let attack = base.king_safety.attack();
        let scale = f64::from(self.king_attack_scale);
        EvalParams {
            initiative: InitiativeParams {
                development: scaled(reference.development, weight),
                open_lines: scaled(reference.open_lines, weight),
                pawn_storm: scaled(reference.pawn_storm, weight),
                attackers: reference.attackers.map(|score| scaled(score, weight)),
            },
            king_safety: KingSafetyParams {
                own_attack: AttackWeights {
                    knight: scaled(attack.knight, scale),
                    bishop: scaled(attack.bishop, scale),
                    rook: scaled(attack.rook, scale),
                    queen: scaled(attack.queen, scale),
                },
                ..base.king_safety.clone()
            },
            ..base.clone()
        }
    }

    /// Reads a profile from TOML text.
    ///
    /// # Errors
    ///
    /// [`ProfileError`] when the text is not TOML, a key is missing or unknown, a value has the
    /// wrong type, or a value is invalid: a number that is not finite, or a negative
    /// `initiative_weight`, `king_attack_scale`, `sacrifice_see_margin` or
    /// `king_threat_lmr_relief`.
    pub fn from_toml(text: &str) -> Result<Self, ProfileError> {
        let profile: Self = toml::from_str(text).map_err(ProfileError::Toml)?;
        profile.check()?;
        Ok(profile)
    }

    /// The profile as TOML text that [`StyleProfile::from_toml`] reads back as the same profile,
    /// when the profile is valid.
    ///
    /// # Panics
    ///
    /// Never: the profile is one table of numbers and a boolean, which TOML can always write.
    #[must_use]
    pub fn to_toml(&self) -> String {
        // Invariant: one table of numbers and a boolean, which TOML can always write; the test
        // `written_profiles_read_back` checks it.
        toml::to_string(self).expect("a profile is one table of numbers and a boolean")
    }

    /// Refuses the values that [`StyleProfile::from_toml`] refuses after parsing.
    fn check(&self) -> Result<(), ProfileError> {
        let floats = [
            ("initiative_weight", self.initiative_weight),
            ("king_attack_scale", self.king_attack_scale),
        ];
        for (key, value) in floats {
            if !value.is_finite() {
                return Err(ProfileError::Invalid {
                    key,
                    reason: "must be a finite number",
                });
            }
            if value < 0.0 {
                return Err(ProfileError::Invalid {
                    key,
                    reason: "must not be negative",
                });
            }
        }
        let integers = [
            ("sacrifice_see_margin", self.sacrifice_see_margin),
            ("king_threat_lmr_relief", self.king_threat_lmr_relief),
        ];
        match integers.into_iter().find(|&(_, value)| value < 0) {
            Some((key, _)) => Err(ProfileError::Invalid {
                key,
                reason: "must not be negative",
            }),
            None => Ok(()),
        }
    }
}

/// The value at `level` of the way from `from` to `to`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a value between two `f32` values fits an `f32`"
)]
fn between(from: f32, to: f32, level: f64) -> f32 {
    (f64::from(from) + (f64::from(to) - f64::from(from)) * level) as f32
}

/// The integer nearest to the value at `level` of the way from `from` to `to`, halves away from
/// zero.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a value between two `i32` values fits an `i32`"
)]
fn rounded_between(from: i32, to: i32, level: f64) -> i32 {
    (f64::from(from) + (f64::from(to) - f64::from(from)) * level).round() as i32
}

/// `score` times `factor`, each phase rounded to the nearest integer; a product beyond the range
/// of `i32` saturates.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a cast from `f64` to `i32` saturates, which is the bound wanted"
)]
fn scaled(score: TaperedScore, factor: f64) -> TaperedScore {
    let times = |value: i32| (f64::from(value) * factor).round() as i32;
    TaperedScore::new(times(score.mg()), times(score.eg()))
}

/// A profile that could not be read.
#[derive(Debug)]
pub enum ProfileError {
    /// The text is not TOML, a key is missing or unknown, or a value has the wrong type.
    Toml(toml::de::Error),
    /// A value is not one a profile allows.
    Invalid {
        /// The key of the value.
        key: &'static str,
        /// What the value must be.
        reason: &'static str,
    },
}

/// Names the problem and, for TOML, where it is in the text.
impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Toml(error) => write!(f, "invalid style profile: {error}"),
            Self::Invalid { key, reason } => write!(f, "invalid style profile: `{key}` {reason}"),
        }
    }
}

/// The source is the error of the TOML reader, if any.
impl Error for ProfileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Toml(error) => Some(error),
            Self::Invalid { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use beast_core::types::Color;
    use beast_eval::{ClassicalEval, Term};

    use super::*;

    /// `NEUTRAL` with `component` set to its value in `from`.
    fn with(component: Component, from: StyleProfile) -> StyleProfile {
        let mut profile = StyleProfile::NEUTRAL;
        match component {
            Component::InitiativeWeight => profile.initiative_weight = from.initiative_weight,
            Component::KingAttackScale => profile.king_attack_scale = from.king_attack_scale,
            Component::SacrificeSeeMargin => {
                profile.sacrifice_see_margin = from.sacrifice_see_margin;
            }
            Component::KingThreatLmrRelief => {
                profile.king_threat_lmr_relief = from.king_threat_lmr_relief;
            }
            Component::KingThreatNoFutility => {
                profile.king_threat_no_futility = from.king_threat_no_futility;
            }
            Component::Contempt => profile.contempt = from.contempt,
        }
        profile
    }

    /// The profile of `text`, which the test knows to be valid.
    fn read(text: &str) -> StyleProfile {
        StyleProfile::from_toml(text).unwrap_or_else(|error| panic!("{text}: {error}"))
    }

    /// The TOML of `MAX`, which every test of refused text changes in one place.
    const MAX_TOML: &str = "initiative_weight = 1.0\nking_attack_scale = 2.0\n\
        sacrifice_see_margin = 200\nking_threat_lmr_relief = 2\n\
        king_threat_no_futility = true\ncontempt = 50\n";

    /// The integer between two values starts from `from`, which the neutral profile leaves at
    /// 0, and rounds halves away from zero.
    #[test]
    fn rounded_between_starts_from_the_first_value() {
        assert_eq!(rounded_between(10, 20, 0.5), 15);
        assert_eq!(rounded_between(20, 10, 0.25), 18);
        assert_eq!(rounded_between(0, 3, 0.5), 2);
        assert_eq!(rounded_between(0, -3, 0.5), -2);
    }

    /// The constants hold the values of ADR 0058, `MAX` as calibrated by ADR 0066.
    #[test]
    fn neutral_and_max() {
        assert_eq!(read(MAX_TOML), StyleProfile::MAX);
        let neutral = "initiative_weight = 0\nking_attack_scale = 1\nsacrifice_see_margin = 0\n\
            king_threat_lmr_relief = 0\nking_threat_no_futility = false\ncontempt = 0\n";
        assert_eq!(read(neutral), StyleProfile::NEUTRAL);
    }

    /// Written profiles read back as the same profiles.
    #[test]
    fn written_profiles_read_back() {
        let negative_contempt = StyleProfile {
            contempt: -30,
            ..StyleProfile::MAX
        };
        for profile in [
            StyleProfile::NEUTRAL,
            StyleProfile::MAX,
            StyleProfile::at_level(0.3),
            StyleProfile::at_level(0.85),
            negative_contempt,
        ] {
            assert_eq!(read(&profile.to_toml()), profile);
        }
    }

    /// An unknown key, a missing key and a value of the wrong type are errors of the TOML
    /// reader.
    #[test]
    fn misshapen_profiles_are_errors() {
        let mut texts = vec![
            format!("{MAX_TOML}aggression = 1.0\n"),
            format!("[style]\n{MAX_TOML}"),
            MAX_TOML.replace("contempt = 50", "contempt = 50.5"),
            MAX_TOML.replace("contempt = 50", "contempt = \"50\""),
            MAX_TOML.replace("= true", "= 1"),
            MAX_TOML.replace("= 1.0", "= [1.0]"),
            String::from("initiative_weight = "),
        ];
        texts.extend(MAX_TOML.lines().map(|line| MAX_TOML.replace(line, "")));
        for text in texts {
            assert_ne!(text, MAX_TOML);
            let Err(error @ ProfileError::Toml(_)) = StyleProfile::from_toml(&text) else {
                panic!("{text} was read");
            };
            assert!(error.to_string().starts_with("invalid style profile: "));
            assert!(error.source().is_some());
        }
    }

    /// A number that is not finite, or negative where only non-negative ones make sense, names
    /// its key; a negative contempt is allowed.
    #[test]
    fn invalid_values_are_errors() {
        let cases = [
            (
                "initiative_weight = 1.0",
                "initiative_weight = nan",
                "initiative_weight",
            ),
            (
                "initiative_weight = 1.0",
                "initiative_weight = inf",
                "initiative_weight",
            ),
            (
                "initiative_weight = 1.0",
                "initiative_weight = -0.5",
                "initiative_weight",
            ),
            (
                "king_attack_scale = 2.0",
                "king_attack_scale = -inf",
                "king_attack_scale",
            ),
            (
                "king_attack_scale = 2.0",
                "king_attack_scale = -1",
                "king_attack_scale",
            ),
            (
                "sacrifice_see_margin = 200",
                "sacrifice_see_margin = -1",
                "sacrifice_see_margin",
            ),
            (
                "king_threat_lmr_relief = 2",
                "king_threat_lmr_relief = -2",
                "king_threat_lmr_relief",
            ),
        ];
        for (from, to, key) in cases {
            let text = MAX_TOML.replace(from, to);
            assert_ne!(text, MAX_TOML);
            let Err(error @ ProfileError::Invalid { key: named, .. }) =
                StyleProfile::from_toml(&text)
            else {
                panic!("{text} was not refused as invalid");
            };
            assert_eq!(named, key);
            assert!(error.to_string().contains(key));
            assert!(error.source().is_none());
        }
        let negative = read(&MAX_TOML.replace("contempt = 50", "contempt = -20"));
        assert_eq!(negative.contempt, -20);
        let zero = read(&MAX_TOML.replace("initiative_weight = 1.0", "initiative_weight = -0.0"));
        assert_eq!(zero.initiative_weight.to_bits(), (-0.0_f32).to_bits());
    }

    /// The levels of ADR 0058: linear numbers rounded half away from zero, booleans from 0.5,
    /// and the level bounded to [0, 1].
    #[test]
    fn levels() {
        assert_eq!(StyleProfile::at_level(0.0), StyleProfile::NEUTRAL);
        assert_eq!(StyleProfile::at_level(1.0), StyleProfile::MAX);
        assert_eq!(
            StyleProfile::at_level(0.25),
            StyleProfile {
                initiative_weight: 0.25,
                king_attack_scale: 1.25,
                sacrifice_see_margin: 50,
                king_threat_lmr_relief: 1,
                king_threat_no_futility: false,
                contempt: 13,
            }
        );
        assert_eq!(
            StyleProfile::at_level(0.5),
            StyleProfile {
                initiative_weight: 0.5,
                king_attack_scale: 1.5,
                sacrifice_see_margin: 100,
                king_threat_lmr_relief: 1,
                king_threat_no_futility: true,
                contempt: 25,
            }
        );
        let below = StyleProfile::at_level(0.49);
        assert!(!below.king_threat_no_futility);
        assert_eq!(below.king_threat_lmr_relief, 1);
        assert_eq!(StyleProfile::at_level(0.24).king_threat_lmr_relief, 0);
        for level in [-1.0, -0.0, f32::NEG_INFINITY, f32::NAN] {
            assert_eq!(
                StyleProfile::at_level(level),
                StyleProfile::NEUTRAL,
                "{level}"
            );
        }
        for level in [1.5, 100.0, f32::INFINITY] {
            assert_eq!(StyleProfile::at_level(level), StyleProfile::MAX, "{level}");
        }
    }

    /// No parameter decreases as the level rises.
    #[test]
    fn levels_only_rise() {
        let levels: Vec<_> = (0_u8..=100)
            .map(|percent| StyleProfile::at_level(f32::from(percent) / 100.0))
            .collect();
        for pair in levels.windows(2) {
            let [low, high] = pair else {
                panic!("windows of two");
            };
            assert!(low.initiative_weight <= high.initiative_weight);
            assert!(low.king_attack_scale <= high.king_attack_scale);
            assert!(low.sacrifice_see_margin <= high.sacrifice_see_margin);
            assert!(low.king_threat_lmr_relief <= high.king_threat_lmr_relief);
            assert!(low.king_threat_no_futility <= high.king_threat_no_futility);
            assert!(low.contempt <= high.contempt);
        }
    }

    /// `only` turns on the one parameter it names, at the value of `at_level`, and leaves every
    /// other parameter neutral.
    #[test]
    fn only_one_component() {
        for component in Component::ALL {
            assert_eq!(StyleProfile::only(component, 0.0), StyleProfile::NEUTRAL);
            for level in [0.25, 0.5, 1.0] {
                let leveled = StyleProfile::at_level(level);
                assert_eq!(
                    StyleProfile::only(component, level),
                    with(component, leveled),
                    "{component:?} {level}"
                );
            }
            assert_ne!(
                StyleProfile::only(component, 1.0),
                StyleProfile::NEUTRAL,
                "{component:?}"
            );
        }
    }

    /// The reference file holds valid weights that it reads back, each in favor of the side it
    /// counts for and more for more attackers.
    #[test]
    fn reference_weights_read_back() {
        let reference = &*REFERENCE_WEIGHTS;
        let written = toml::to_string(reference).unwrap_or_else(|error| panic!("{error}"));
        let read: InitiativeParams =
            toml::from_str(&written).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(&read, reference);
        let positive = |score: TaperedScore| score.mg() > 0 && score.eg() >= 0;
        assert!(positive(reference.development));
        assert!(positive(reference.open_lines));
        assert!(positive(reference.pawn_storm));
        assert!(
            reference.attackers[1..]
                .iter()
                .all(|&score| positive(score))
        );
        assert!(
            reference
                .attackers
                .windows(2)
                .all(|w| w[0].mg() < w[1].mg())
        );
    }

    /// The neutral profile keeps the default weights exactly.
    #[test]
    fn neutral_weights_are_the_default() {
        let base = EvalParams::default();
        assert_eq!(StyleProfile::NEUTRAL.eval_params(&base), base);
        assert_eq!(StyleProfile::at_level(0.0).eval_params(&base), base);
    }

    /// `initiative_weight` scales the reference initiative weights, rounded, and changes no
    /// other weight.
    #[test]
    fn initiative_weight_scales_the_reference() {
        let base = EvalParams::default();
        let reference = &*REFERENCE_WEIGHTS;
        let full = StyleProfile::only(Component::InitiativeWeight, 1.0).eval_params(&base);
        assert_eq!(&full.initiative, reference);
        let half = StyleProfile {
            initiative_weight: 0.5,
            ..StyleProfile::NEUTRAL
        }
        .eval_params(&base);
        // Half of an integer, halves away from zero.
        let half_of = |value: i32| value / 2 + value % 2;
        let halved =
            |score: TaperedScore| TaperedScore::new(half_of(score.mg()), half_of(score.eg()));
        assert_eq!(half.initiative.development, halved(reference.development));
        assert_eq!(half.initiative.open_lines, halved(reference.open_lines));
        assert_eq!(half.initiative.pawn_storm, halved(reference.pawn_storm));
        assert_eq!(half.initiative.attackers, reference.attackers.map(halved));
        for params in [full, half] {
            assert_eq!(
                EvalParams {
                    initiative: base.initiative.clone(),
                    ..params
                },
                base
            );
        }
    }

    /// `king_attack_scale` scales the own attack weights only: the attack weights of the other
    /// side and the pawn shield, the engine's defense, stay as they are.
    #[test]
    fn king_attack_scale_scales_the_own_attack() {
        let base = EvalParams::default();
        let attack = base.king_safety.attack();
        let doubled = StyleProfile::only(Component::KingAttackScale, 1.0).eval_params(&base);
        assert_eq!(
            doubled.king_safety.own_attack,
            AttackWeights {
                knight: attack.knight * 2,
                bishop: attack.bishop * 2,
                rook: attack.rook * 2,
                queen: attack.queen * 2,
            }
        );
        let third = StyleProfile {
            king_attack_scale: 1.0 / 3.0,
            ..StyleProfile::NEUTRAL
        }
        .eval_params(&base);
        assert_eq!(third.king_safety.own_attack.queen, TaperedScore::new(3, 0));
        assert_eq!(third.king_safety.own_attack.knight, TaperedScore::new(3, 0));
        for params in [doubled, third] {
            assert_eq!(params.king_safety.attack(), attack);
            let own_attack = params.king_safety.own_attack;
            assert_ne!(own_attack, attack);
            assert_eq!(
                EvalParams {
                    king_safety: KingSafetyParams {
                        own_attack: attack,
                        ..params.king_safety.clone()
                    },
                    ..params
                },
                base
            );
        }
    }

    /// In the evaluation, a higher king attack scale raises the attack of the own side on the
    /// enemy king and nothing else: the attack of the other side on the own king, which the
    /// engine defends against, and the own pawn shield keep their values.
    #[test]
    fn king_attack_scale_leaves_the_defense() {
        let pos = beast_core::position::Position::from_fen(
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let base = EvalParams::default();
        let (_, classical) = ClassicalEval::new(base.clone()).evaluate_traced(&pos);
        let params = StyleProfile::only(Component::KingAttackScale, 1.0).eval_params(&base);
        for side in [Color::White, Color::Black] {
            let mut eval = ClassicalEval::new(params.clone());
            eval.set_own_side(Some(side));
            let (_, styled) = eval.evaluate_traced(&pos);
            let own = styled.get(Term::KingAttack, side);
            assert_eq!(own, classical.get(Term::KingAttack, side) * 2, "{side:?}");
            assert_ne!(own, TaperedScore::ZERO);
            for (term, color, contribution) in styled.iter() {
                if (term, color) != (Term::KingAttack, side) {
                    assert_eq!(
                        contribution,
                        classical.get(term, color),
                        "{term:?} {color:?}"
                    );
                }
            }
        }
    }

    /// In the evaluation, `initiative_weight` turns the initiative terms on and changes no
    /// other term.
    #[test]
    fn initiative_weight_turns_the_terms_on() {
        let pos = beast_core::position::Position::from_fen(
            "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let base = EvalParams::default();
        let (_, classical) = ClassicalEval::new(base.clone()).evaluate_traced(&pos);
        let params = StyleProfile::only(Component::InitiativeWeight, 1.0).eval_params(&base);
        let (_, styled) = ClassicalEval::new(params).evaluate_traced(&pos);
        let initiative = [
            Term::Development,
            Term::OpenLines,
            Term::PawnStorm,
            Term::Attackers,
        ];
        for (term, color, contribution) in styled.iter() {
            if initiative.contains(&term) {
                assert_eq!(classical.get(term, color), TaperedScore::ZERO);
            } else {
                assert_eq!(
                    contribution,
                    classical.get(term, color),
                    "{term:?} {color:?}"
                );
            }
        }
        for color in [Color::White, Color::Black] {
            assert_ne!(styled.get(Term::Development, color), TaperedScore::ZERO);
        }
    }
}
