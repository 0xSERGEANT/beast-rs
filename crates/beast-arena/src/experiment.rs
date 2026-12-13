//! [`Experiment`], an experiment read from its TOML file, checked, with the profile of every
//! configuration and engine opponent (ADR 0061).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use beast_engine::{Component, StyleProfile};
use serde::Deserialize;

/// The name of each component in an experiment file: the key of its parameter in a profile.
const COMPONENTS: [(&str, Component); 6] = [
    ("initiative_weight", Component::InitiativeWeight),
    ("king_attack_scale", Component::KingAttackScale),
    ("sacrifice_see_margin", Component::SacrificeSeeMargin),
    ("king_threat_lmr_relief", Component::KingThreatLmrRelief),
    ("king_threat_no_futility", Component::KingThreatNoFutility),
    ("contempt", Component::Contempt),
];

/// An experiment: every configuration plays every opponent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Experiment {
    /// The name, also of its directory under `target/arena/`.
    pub(crate) name: String,
    /// The research questions it answers.
    pub(crate) question: String,
    /// The games of each match, two per position.
    pub(crate) games: u32,
    /// The EPD file of the starting positions, relative to the current directory.
    pub(crate) positions: PathBuf,
    /// The seed that fastchess gets as `-srand`.
    pub(crate) seed: u64,
    /// The games fastchess plays at once.
    pub(crate) concurrency: u32,
    /// The time of every move, in milliseconds.
    pub(crate) movetime_ms: u32,
    /// How late a move may be before it loses on time, in milliseconds.
    pub(crate) timemargin_ms: u32,
    /// The engines under test.
    pub(crate) configurations: Vec<Configuration>,
    /// The engines they play.
    pub(crate) opponents: Vec<Opponent>,
}

/// An engine under test: the engine with a profile.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Configuration {
    /// The name, unique in the experiment.
    pub(crate) name: String,
    /// The profile it plays.
    pub(crate) profile: StyleProfile,
}

/// An engine that the configurations play.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Opponent {
    /// The same engine with a profile.
    Engine {
        /// The name, unique in the experiment.
        name: String,
        /// The profile it plays.
        profile: StyleProfile,
    },
    /// Stockfish limited to a strength.
    Stockfish {
        /// The name, unique in the experiment.
        name: String,
        /// The `UCI_Elo` it plays at.
        elo: u32,
    },
}

impl Opponent {
    /// The name of the opponent.
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Engine { name, .. } | Self::Stockfish { name, .. } => name,
        }
    }
}

impl Experiment {
    /// The experiment of the file `path`.
    ///
    /// # Errors
    ///
    /// When the file cannot be read or is not a valid experiment.
    pub(crate) fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("invalid experiment {}", path.display()))
    }

    /// The experiment of the TOML `text`.
    ///
    /// # Errors
    ///
    /// When a key is missing or unknown, or a value is not allowed: an odd or zero number of
    /// games, a name that is not a plain file name or is used twice, a level outside [0, 1], an
    /// unknown component, or an opponent without exactly one of `level` and `stockfish_elo`.
    pub(crate) fn parse(text: &str) -> Result<Self> {
        let file: File = toml::from_str(text)?;
        check_name(&file.name)?;
        ensure!(
            file.games > 0 && file.games.is_multiple_of(2),
            "`games` must be even and above 0, as every position is played twice: {}",
            file.games
        );
        ensure!(file.concurrency > 0, "`concurrency` must be above 0");
        ensure!(file.movetime_ms > 0, "`movetime_ms` must be above 0");
        ensure!(
            !file.configuration.is_empty(),
            "an experiment needs a `[[configuration]]`"
        );
        ensure!(
            !file.opponent.is_empty(),
            "an experiment needs an `[[opponent]]`"
        );
        let mut names = BTreeSet::new();
        let configurations = file
            .configuration
            .into_iter()
            .map(|raw| {
                check_unique(&mut names, &raw.name)?;
                let profile = profile(raw.level, raw.only.as_deref())
                    .with_context(|| format!("configuration `{}`", raw.name))?;
                Ok(Configuration {
                    name: raw.name,
                    profile,
                })
            })
            .collect::<Result<_>>()?;
        let opponents = file
            .opponent
            .into_iter()
            .map(|raw| {
                check_unique(&mut names, &raw.name)?;
                opponent(raw)
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            name: file.name,
            question: file.question,
            games: file.games,
            positions: file.positions,
            seed: file.seed,
            concurrency: file.concurrency,
            movetime_ms: file.movetime_ms,
            timemargin_ms: file.timemargin_ms,
            configurations,
            opponents,
        })
    }

    /// Every match: each configuration against each opponent, configurations first.
    pub(crate) fn matches(&self) -> impl Iterator<Item = (&Configuration, &Opponent)> {
        self.configurations.iter().flat_map(move |configuration| {
            self.opponents
                .iter()
                .map(move |opponent| (configuration, opponent))
        })
    }
}

/// The opponent of `raw`: an engine of `level` or Stockfish at `stockfish_elo`.
fn opponent(raw: RawOpponent) -> Result<Opponent> {
    match (raw.level, raw.stockfish_elo) {
        (Some(level), None) => Ok(Opponent::Engine {
            profile: profile(level, None).with_context(|| format!("opponent `{}`", raw.name))?,
            name: raw.name,
        }),
        (None, Some(elo)) => {
            ensure!(
                elo > 0,
                "opponent `{}`: `stockfish_elo` must be above 0",
                raw.name
            );
            Ok(Opponent::Stockfish {
                name: raw.name,
                elo,
            })
        }
        _ => bail!(
            "opponent `{}` needs exactly one of `level` and `stockfish_elo`",
            raw.name
        ),
    }
}

/// The profile at `level` of the axis, or of the component `only` alone.
fn profile(level: f32, only: Option<&str>) -> Result<StyleProfile> {
    ensure!(
        (0.0..=1.0).contains(&level),
        "`level` must be in [0, 1]: {level}"
    );
    let Some(only) = only else {
        return Ok(StyleProfile::at_level(level));
    };
    let Some(&(_, component)) = COMPONENTS.iter().find(|(name, _)| *name == only) else {
        let names: Vec<_> = COMPONENTS.iter().map(|(name, _)| *name).collect();
        bail!("unknown component `{only}`; one of {}", names.join(", "));
    };
    Ok(StyleProfile::only(component, level))
}

/// Refuses a name that is not a plain file name: empty, or with a character other than ASCII
/// letters, digits, `-`, `_` and `.`, or starting with anything but a letter or digit.
fn check_name(name: &str) -> Result<()> {
    let plain = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let first = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric());
    ensure!(
        plain && first,
        "`{name}` is not a plain name of letters, digits, `-`, `_` and `.`"
    );
    Ok(())
}

/// Refuses a name that is not plain or that `names` already holds, and adds it.
fn check_unique(names: &mut BTreeSet<String>, name: &str) -> Result<()> {
    check_name(name)?;
    ensure!(
        names.insert(name.to_owned()),
        "the name `{name}` is used twice"
    );
    Ok(())
}

/// The keys of an experiment file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// [`Experiment::name`].
    name: String,
    /// [`Experiment::question`].
    question: String,
    /// [`Experiment::games`].
    games: u32,
    /// [`Experiment::positions`].
    positions: PathBuf,
    /// [`Experiment::seed`].
    seed: u64,
    /// [`Experiment::concurrency`].
    concurrency: u32,
    /// [`Experiment::movetime_ms`].
    movetime_ms: u32,
    /// [`Experiment::timemargin_ms`].
    timemargin_ms: u32,
    /// The configurations, `[[configuration]]`.
    configuration: Vec<RawConfiguration>,
    /// The opponents, `[[opponent]]`.
    opponent: Vec<RawOpponent>,
}

/// The keys of a `[[configuration]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfiguration {
    /// The name.
    name: String,
    /// The level of the axis, or of `only`.
    level: f32,
    /// The one component turned on, if any.
    only: Option<String>,
}

/// The keys of an `[[opponent]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOpponent {
    /// The name.
    name: String,
    /// The level of the same engine.
    level: Option<f32>,
    /// The `UCI_Elo` of Stockfish.
    stockfish_elo: Option<u32>,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The experiment file `name` of `experiments/`.
    pub(crate) fn experiment(name: &str) -> Experiment {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("experiments")
            .join(name);
        Experiment::read(&path).unwrap_or_else(|error| panic!("{error:#}"))
    }

    /// The opponent at level 0 of E1 and E2.
    fn level_zero() -> Opponent {
        Opponent::Engine {
            name: "level-0".to_owned(),
            profile: StyleProfile::NEUTRAL,
        }
    }

    /// E1 is the levels 0.25 to 1.0 against level 0, 2000 games each.
    #[test]
    fn e1_is_the_aggression_scale() {
        let e1 = experiment("e1.toml");
        assert_eq!((e1.name.as_str(), e1.question.as_str()), ("e1", "RQ1, RQ2"));
        assert_eq!(e1.games, 2000);
        let levels: Vec<_> = e1.configurations.iter().map(|c| c.profile).collect();
        assert_eq!(
            levels,
            [0.25, 0.5, 0.75, 1.0].map(StyleProfile::at_level).to_vec()
        );
        assert_eq!(e1.opponents, [level_zero()]);
    }

    /// E2 is each component alone at level 1.0 against level 0, 1000 games each.
    #[test]
    fn e2_is_the_ablation() {
        let e2 = experiment("e2.toml");
        assert_eq!(e2.games, 1000);
        let profiles: Vec<_> = e2.configurations.iter().map(|c| c.profile).collect();
        assert_eq!(
            profiles,
            Component::ALL.map(|c| StyleProfile::only(c, 1.0)).to_vec()
        );
        assert_eq!(e2.opponents, [level_zero()]);
    }

    /// E3 is the levels 0 and 1.0 against Stockfish at three levels, 1000 games each.
    #[test]
    fn e3_is_the_opponent_strength() {
        let e3 = experiment("e3.toml");
        assert_eq!((e3.games, e3.question.as_str()), (1000, "RQ3"));
        let profiles: Vec<_> = e3.configurations.iter().map(|c| c.profile).collect();
        assert_eq!(profiles, [StyleProfile::NEUTRAL, StyleProfile::MAX]);
        let elos: Vec<_> = e3
            .opponents
            .iter()
            .map(|opponent| match opponent {
                Opponent::Stockfish { elo, .. } => *elo,
                Opponent::Engine { .. } => panic!("{opponent:?} is not Stockfish"),
            })
            .collect();
        assert_eq!(elos, [1320, 1600, 2000]);
    }

    /// The three experiments are the 20 000 games of section 12, every one with the same
    /// positions, time and concurrency.
    #[test]
    fn experiments_add_up() {
        let all = ["e1.toml", "e2.toml", "e3.toml"].map(experiment);
        let games: u64 = all
            .iter()
            .map(|e| u64::from(e.games) * e.matches().count() as u64)
            .sum();
        assert_eq!(games, 20_000);
        for e in &all {
            assert_eq!(e.positions, Path::new("xtask/data/sprt.epd"));
            assert_eq!(
                (e.movetime_ms, e.timemargin_ms, e.concurrency),
                (50, 100, 8)
            );
        }
        let seeds: BTreeSet<_> = all.iter().map(|e| e.seed).collect();
        assert_eq!(seeds.len(), 3);
    }

    /// Matches pair every configuration with every opponent, configurations first.
    #[test]
    fn matches_cross_configurations_and_opponents() {
        let e3 = experiment("e3.toml");
        let names: Vec<_> = e3
            .matches()
            .map(|(c, o)| format!("{}/{}", c.name, o.name()))
            .collect();
        assert_eq!(
            names,
            [
                "level-0/stockfish-1320",
                "level-0/stockfish-1600",
                "level-0/stockfish-2000",
                "level-1/stockfish-1320",
                "level-1/stockfish-1600",
                "level-1/stockfish-2000",
            ]
        );
    }

    /// A small valid experiment, which each refused case changes in one place.
    pub(crate) const SMALL: &str = "name = \"small\"\nquestion = \"RQ1\"\ngames = 4\n\
        positions = \"positions.epd\"\nseed = 7\nconcurrency = 2\nmovetime_ms = 50\n\
        timemargin_ms = 100\n\n[[configuration]]\nname = \"max\"\nlevel = 1.0\n\n\
        [[configuration]]\nname = \"contempt\"\nonly = \"contempt\"\nlevel = 0.5\n\n\
        [[opponent]]\nname = \"neutral\"\nlevel = 0.0\n\n\
        [[opponent]]\nname = \"sf\"\nstockfish_elo = 1500\n";

    /// The small experiment reads as written.
    #[test]
    fn small_experiment() {
        let small = Experiment::parse(SMALL).unwrap_or_else(|error| panic!("{error:#}"));
        assert_eq!(small.configurations[1].profile.contempt, 25);
        assert_eq!(
            small.opponents[1],
            Opponent::Stockfish {
                name: "sf".to_owned(),
                elo: 1500
            }
        );
        assert_eq!(small.matches().count(), 4);
    }

    /// Every refused case names its problem.
    #[test]
    fn refused_experiments() {
        let cases = [
            (
                SMALL.replace("seed = 7\n", "seed = 7\nrounds = 2\n"),
                "unknown field",
            ),
            (SMALL.replace("seed = 7\n", ""), "missing field"),
            (SMALL.replace("games = 4", "games = 5"), "even"),
            (SMALL.replace("games = 4", "games = 0"), "even"),
            (
                SMALL.replace("concurrency = 2", "concurrency = 0"),
                "concurrency",
            ),
            (
                SMALL.replace("movetime_ms = 50", "movetime_ms = 0"),
                "movetime_ms",
            ),
            (
                SMALL.replace("only = \"contempt\"", "only = \"courage\""),
                "unknown component",
            ),
            (SMALL.replace("level = 1.0", "level = 1.5"), "[0, 1]"),
            (SMALL.replace("level = 1.0", "level = -0.5"), "[0, 1]"),
            (SMALL.replace("level = 1.0", "level = nan"), "[0, 1]"),
            (
                SMALL.replace("name = \"sf\"", "name = \"max\""),
                "used twice",
            ),
            (
                SMALL.replace("name = \"sf\"", "name = \"../sf\""),
                "plain name",
            ),
            (
                SMALL.replace("name = \"sf\"", "name = \"sf/x\""),
                "plain name",
            ),
            (
                SMALL.replace("name = \"sf\"", "name = \"s f\""),
                "plain name",
            ),
            (
                SMALL.replace("name = \"small\"", "name = \"\""),
                "plain name",
            ),
            (
                SMALL.replace("name = \"small\"", "name = \".hidden\""),
                "plain name",
            ),
            (
                SMALL.replace("stockfish_elo = 1500", "stockfish_elo = 1500\nlevel = 0.0"),
                "exactly one",
            ),
            (SMALL.replace("stockfish_elo = 1500", ""), "exactly one"),
            (
                SMALL.replace("stockfish_elo = 1500", "stockfish_elo = 0"),
                "above 0",
            ),
            (
                SMALL.split("[[opponent]]").next().unwrap_or("").to_owned(),
                "missing field",
            ),
        ];
        for (text, problem) in cases {
            assert_ne!(text, SMALL);
            let Err(error) = Experiment::parse(&text) else {
                panic!("accepted:\n{text}");
            };
            let message = format!("{error:#}");
            assert!(message.contains(problem), "{problem}: {message}");
        }
    }
}
