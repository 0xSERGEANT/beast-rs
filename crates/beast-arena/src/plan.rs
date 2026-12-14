//! `beast-arena plan`: the [`Plan`] of an experiment, every match with what its run needs, and the
//! profile files of its engines (ADR 0061).

use std::path::Path;

use anyhow::{Context, Result, ensure};
use beast_engine::StyleProfile;
use serde::{Deserialize, Serialize};

use crate::experiment::{Experiment, Opponent};

/// The plan of an experiment, `plan.toml`: everything `run` needs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plan {
    /// The name of the experiment.
    pub(crate) experiment: String,
    /// The research questions it answers.
    pub(crate) question: String,
    /// The EPD file of the starting positions.
    pub(crate) positions: String,
    /// The seed fastchess gets as `-srand`.
    pub(crate) seed: u64,
    /// The games fastchess plays at once.
    pub(crate) concurrency: u32,
    /// The time of every move, in milliseconds.
    pub(crate) movetime_ms: u32,
    /// How late a move may be before it loses on time, in milliseconds.
    pub(crate) timemargin_ms: u32,
    /// Every match, in the order of the experiment.
    pub(crate) matches: Vec<Match>,
}

/// One match of a plan: a configuration against an opponent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Match {
    /// `<configuration>-vs-<opponent>`, also the name of its PGN.
    pub(crate) name: String,
    /// The name of the configuration, its engine name in the PGN.
    pub(crate) configuration: String,
    /// The name of the opponent, its engine name in the PGN.
    pub(crate) opponent: String,
    /// The games of the match, two per position.
    pub(crate) games: u32,
    /// The profile file of the configuration.
    pub(crate) profile: String,
    /// The profile file of an engine opponent.
    pub(crate) opponent_profile: Option<String>,
    /// The `UCI_Elo` of a Stockfish opponent.
    pub(crate) stockfish_elo: Option<u32>,
    /// The PGN the match is written to.
    pub(crate) pgn: String,
}

/// The directory of the experiment `name`, relative to the current directory (ADR 0060).
pub(crate) fn directory(name: &str) -> String {
    format!("target/arena/{name}")
}

/// The path of the plan of the experiment `name`.
pub(crate) fn plan_path(name: &str) -> String {
    format!("{}/plan.toml", directory(name))
}

/// The plan of `experiment` and the profile of every file it names, in the order of the plan.
pub(crate) fn plan(experiment: &Experiment) -> (Plan, Vec<(String, StyleProfile)>) {
    let directory = directory(&experiment.name);
    let profile_path = |name: &str| format!("{directory}/profiles/{name}.toml");
    let mut profiles: Vec<(String, StyleProfile)> = Vec::new();
    let mut keep = |path: String, profile: StyleProfile| {
        if !profiles.iter().any(|(known, _)| *known == path) {
            profiles.push((path.clone(), profile));
        }
        path
    };
    let matches = experiment
        .matches()
        .map(|(configuration, opponent)| {
            let name = format!("{}-vs-{}", configuration.name, opponent.name());
            let (opponent_profile, stockfish_elo) = match opponent {
                Opponent::Engine { name, profile } => {
                    (Some(keep(profile_path(name), *profile)), None)
                }
                Opponent::Stockfish { elo, .. } => (None, Some(*elo)),
            };
            Match {
                configuration: configuration.name.clone(),
                opponent: opponent.name().to_owned(),
                games: experiment.games,
                profile: keep(profile_path(&configuration.name), configuration.profile),
                opponent_profile,
                stockfish_elo,
                pgn: format!("{directory}/{name}.pgn"),
                name,
            }
        })
        .collect();
    let plan = Plan {
        experiment: experiment.name.clone(),
        question: experiment.question.clone(),
        positions: experiment.positions.to_string_lossy().replace('\\', "/"),
        seed: experiment.seed,
        concurrency: experiment.concurrency,
        movetime_ms: experiment.movetime_ms,
        timemargin_ms: experiment.timemargin_ms,
        matches,
    };
    (plan, profiles)
}

/// The number of positions in the EPD `text`: its lines that are not empty.
pub(crate) fn count_positions(text: &str) -> usize {
    text.lines().filter(|line| !line.trim().is_empty()).count()
}

/// Plans `experiment` from the directory `cwd`: checks that its positions file holds a position
/// for every pair of games, and writes the plan and the profiles under `target/arena/<name>/`.
///
/// # Errors
///
/// When the positions file cannot be read or holds too few positions, or a file cannot be
/// written.
pub(crate) fn run(cwd: &Path, experiment: &Experiment) -> Result<Plan> {
    let positions = cwd.join(&experiment.positions);
    let text = std::fs::read_to_string(&positions)
        .with_context(|| format!("failed to read {}", positions.display()))?;
    let count = count_positions(&text);
    let pairs = usize::try_from(experiment.games / 2)?;
    ensure!(
        count >= pairs,
        "{} holds {count} positions, and {} games need {pairs}",
        positions.display(),
        experiment.games
    );
    let (plan, profiles) = plan(experiment);
    std::fs::create_dir_all(cwd.join(directory(&experiment.name)).join("profiles"))
        .context("failed to create the directory of the experiment")?;
    for (path, profile) in &profiles {
        let text = format!(
            "# A profile of the experiment {}, written by `beast-arena plan`.\n{}",
            experiment.name,
            profile.to_toml()
        );
        write(&cwd.join(path), &text)?;
    }
    write(&cwd.join(plan_path(&experiment.name)), &plan.to_toml())?;
    println!(
        "plan: {} matches of {} games in {}",
        plan.matches.len(),
        experiment.games,
        directory(&experiment.name)
    );
    Ok(plan)
}

impl Plan {
    /// The plan as TOML.
    ///
    /// # Panics
    ///
    /// Never: a plan is tables of strings and integers, which TOML can always write.
    pub(crate) fn to_toml(&self) -> String {
        // Invariant: tables of strings and integers, which TOML can always write; the test
        // `plans_read_back` checks it.
        toml::to_string(self).expect("a plan is tables of strings and integers")
    }

    /// The plan of the experiment `name`, written by `plan` under `cwd`.
    ///
    /// # Errors
    ///
    /// When the plan cannot be read, as before `plan` has run, or is not a plan.
    pub(crate) fn read(cwd: &Path, name: &str) -> Result<Self> {
        let path = cwd.join(plan_path(name));
        let text = std::fs::read_to_string(&path).with_context(|| {
            format!(
                "failed to read {}; run `beast-arena plan` first",
                path.display()
            )
        })?;
        toml::from_str(&text).with_context(|| format!("invalid plan {}", path.display()))
    }
}

/// Writes `text` to `path`.
fn write(path: &Path, text: &str) -> Result<()> {
    std::fs::write(path, text).with_context(|| format!("failed to write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::experiment::tests::{SMALL, TABLE, experiment};

    /// The small experiment of the experiment tests.
    fn small() -> Experiment {
        Experiment::parse(SMALL).unwrap_or_else(|error| panic!("{error:#}"))
    }

    /// Every match of the plan names its engines, games, profiles and PGN, and every engine has
    /// one profile file.
    #[test]
    fn plan_of_the_small_experiment() {
        let (plan, profiles) = plan(&small());
        assert_eq!(plan.experiment, "small");
        assert_eq!(plan.positions, "positions.epd");
        assert_eq!(
            (
                plan.seed,
                plan.concurrency,
                plan.movetime_ms,
                plan.timemargin_ms
            ),
            (7, 2, 50, 100)
        );
        let names: Vec<_> = plan.matches.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "max-vs-neutral",
                "max-vs-sf",
                "contempt-vs-neutral",
                "contempt-vs-sf"
            ]
        );
        let first = &plan.matches[0];
        assert_eq!(
            first,
            &Match {
                name: "max-vs-neutral".to_owned(),
                configuration: "max".to_owned(),
                opponent: "neutral".to_owned(),
                games: 4,
                profile: "target/arena/small/profiles/max.toml".to_owned(),
                opponent_profile: Some("target/arena/small/profiles/neutral.toml".to_owned()),
                stockfish_elo: None,
                pgn: "target/arena/small/max-vs-neutral.pgn".to_owned(),
            }
        );
        assert_eq!(plan.matches[1].opponent_profile, None);
        assert_eq!(plan.matches[1].stockfish_elo, Some(1500));
        let files: Vec<_> = profiles.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            files,
            [
                "target/arena/small/profiles/neutral.toml",
                "target/arena/small/profiles/max.toml",
                "target/arena/small/profiles/contempt.toml",
            ]
        );
        assert_eq!(profiles[0].1, StyleProfile::NEUTRAL);
        assert_eq!(profiles[1].1, StyleProfile::MAX);
    }

    /// A configuration with a profile table gets that profile as its file, which reads back as
    /// the table (ADR 0065).
    #[test]
    fn plan_of_a_profile_table() {
        let table = Experiment::parse(TABLE).unwrap_or_else(|error| panic!("{error:#}"));
        let (plan, profiles) = plan(&table);
        assert_eq!(
            plan.matches[1].profile,
            "target/arena/table/profiles/scale-2.toml"
        );
        let Some((_, profile)) = profiles
            .iter()
            .find(|(path, _)| path.ends_with("/scale-2.toml"))
        else {
            panic!("no profile file for scale-2: {profiles:?}");
        };
        assert_eq!(*profile, table.configurations[1].profile);
        assert_eq!(profile.sacrifice_see_margin, 400);
        assert_eq!(
            StyleProfile::from_toml(&profile.to_toml()).ok(),
            Some(*profile)
        );
    }

    /// Plans read back as the same plans.
    #[test]
    fn plans_read_back() {
        for (plan, _) in [plan(&small()), plan(&experiment("e3.toml"))] {
            let read: Plan = toml::from_str(&plan.to_toml()).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(read, plan);
        }
    }

    /// The plans of the three experiments hold the matches of section 12.
    #[test]
    fn plans_of_the_experiments() {
        let counts = ["e1.toml", "e2.toml", "e3.toml"].map(|name| {
            let (plan, profiles) = plan(&experiment(name));
            (plan.matches.len(), profiles.len())
        });
        assert_eq!(counts, [(4, 5), (6, 7), (6, 2)]);
    }

    /// A fresh directory for one test, under the temporary directory of the system.
    fn scratch(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("beast-arena-{test}-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap_or_else(|error| panic!("{error}"));
        }
        std::fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("{error}"));
        dir
    }

    /// `plan` writes the plan and the profiles under the directory it runs in, and they read
    /// back as planned.
    #[test]
    fn plan_writes_its_files() {
        let cwd = scratch("plan");
        std::fs::write(cwd.join("positions.epd"), "a\nb\n").unwrap_or_else(|e| panic!("{e}"));
        let written = run(&cwd, &small()).unwrap_or_else(|error| panic!("{error:#}"));
        let read = Plan::read(&cwd, "small").unwrap_or_else(|error| panic!("{error:#}"));
        assert_eq!(read, written);
        let profile = std::fs::read_to_string(cwd.join(&written.matches[0].profile))
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(
            profile.starts_with("# A profile of the experiment small"),
            "{profile}"
        );
        let toml = profile.split_once('\n').map_or("", |(_, rest)| rest);
        assert_eq!(StyleProfile::from_toml(toml).ok(), Some(StyleProfile::MAX));
        std::fs::remove_dir_all(&cwd).unwrap_or_else(|error| panic!("{error}"));
    }

    /// `plan` refuses positions fewer than the pairs of games, and `run` a plan not written.
    #[test]
    fn plan_needs_positions() {
        let cwd = scratch("positions");
        let Err(error) = run(&cwd, &small()) else {
            panic!("planned without a positions file");
        };
        assert!(format!("{error:#}").contains("failed to read"), "{error:#}");
        std::fs::write(cwd.join("positions.epd"), "a\n\n").unwrap_or_else(|e| panic!("{e}"));
        let Err(error) = run(&cwd, &small()) else {
            panic!("planned with one position for two pairs");
        };
        assert!(
            format!("{error:#}").contains("holds 1 positions"),
            "{error:#}"
        );
        let Err(error) = Plan::read(&cwd, "small") else {
            panic!("read a plan that was never written");
        };
        assert!(
            format!("{error:#}").contains("run `beast-arena plan` first"),
            "{error:#}"
        );
        std::fs::remove_dir_all(&cwd).unwrap_or_else(|error| panic!("{error}"));
    }

    /// Positions are the lines of the file that are not empty.
    #[test]
    fn positions_are_lines() {
        assert_eq!(count_positions(""), 0);
        assert_eq!(count_positions("a\n\nb\n  \nc"), 3);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = std::fs::read_to_string(root.join("xtask/data/sprt.epd"))
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(count_positions(&text), 1000);
    }
}
