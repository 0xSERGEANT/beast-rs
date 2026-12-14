//! `beast-arena stats`: the Elo of every match with its 95% interval under the pentanomial model,
//! the style metrics with theirs, `stats.csv` and the charts (ADR 0063).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

use crate::metrics::{GameRow, Outcome, parse_games_csv};
use crate::plan::{Plan, directory};

/// The quantile of the normal distribution for a two-sided 95% interval.
const Z95: f64 = 1.96;

/// The header of `stats.csv`, one row per match.
pub(crate) const STATS_HEADER: &str = "match,configuration,opponent,pairs,left_out_rounds,\
     ll,ld,dd_wl,wd,ww,score,score_low,score_high,elo,elo_low,elo_high,\
     sacrifice_rate,sacrifice_rate_low,sacrifice_rate_high,\
     king_pressure,king_pressure_low,king_pressure_high,\
     decisiveness,decisiveness_low,decisiveness_high,length,length_low,length_high";

/// A value with its 95% interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Interval {
    /// The estimate.
    pub(crate) value: f64,
    /// The lower bound.
    pub(crate) low: f64,
    /// The upper bound.
    pub(crate) high: f64,
}

/// The pairs of a match by their score for the configuration: 0, 0.5, 1, 1.5 and 2, the
/// `LL`, `LD`, `DD` or `WL`, `WD` and `WW` of fastchess.
pub(crate) type Pentanomial = [u32; 5];

/// The pentanomial counts of the games `rows` of one match and the rounds left out with one game.
///
/// # Errors
///
/// When a round has more than two games, or two games with the same color of the configuration.
pub(crate) fn pentanomial(rows: &[&GameRow]) -> Result<(Pentanomial, u32)> {
    let mut rounds: BTreeMap<u32, Vec<&GameRow>> = BTreeMap::new();
    for row in rows {
        rounds.entry(row.round).or_default().push(row);
    }
    let mut counts = [0; 5];
    let mut left_out = 0;
    for (round, games) in rounds {
        match games[..] {
            [_] => left_out += 1,
            [first, second] => {
                ensure!(
                    first.color != second.color,
                    "round {round} has two games with the same color"
                );
                counts[usize::from(halves(first.outcome) + halves(second.outcome))] += 1;
            }
            _ => bail!("round {round} has {} games", games.len()),
        }
    }
    Ok((counts, left_out))
}

/// The half points of `outcome`.
const fn halves(outcome: Outcome) -> u8 {
    match outcome {
        Outcome::Win => 2,
        Outcome::Draw => 1,
        Outcome::Loss => 0,
    }
}

/// The score of the configuration with its interval: the mean `μ` of the pair scores halved to
/// [0, 1], `μ ± 1.96 · σ / √N` bounded to [0, 1], with `σ²` the variance of the pair scores.
///
/// # Errors
///
/// When there are no pairs.
pub(crate) fn score(counts: &Pentanomial) -> Result<Interval> {
    let pairs: u32 = counts.iter().sum();
    ensure!(pairs > 0, "no complete pair of games");
    let n = f64::from(pairs);
    let points = [0.0, 0.25, 0.5, 0.75, 1.0];
    let share = counts.map(|count| f64::from(count) / n);
    let mean: f64 = share.iter().zip(points).map(|(p, x)| p * x).sum();
    let variance: f64 = share
        .iter()
        .zip(points)
        .map(|(p, x)| p * (x - mean).powi(2))
        .sum();
    let half = Z95 * variance.sqrt() / n.sqrt();
    Ok(Interval {
        value: mean,
        low: (mean - half).max(0.0),
        high: (mean + half).min(1.0),
    })
}

/// The logistic Elo of the score `score`: `−400 · log10(1 / s − 1)`, minus or plus infinity at
/// a score of 0 or 1, and 0, not −0, at an even score.
pub(crate) fn elo(score: f64) -> f64 {
    if score <= 0.0 {
        f64::NEG_INFINITY
    } else if score >= 1.0 {
        f64::INFINITY
    } else {
        // Adding 0 turns the −0 of an even score into 0, which prints without a sign.
        -400.0 * (1.0 / score - 1.0).log10() + 0.0
    }
}

/// The Elo of the score `score` and of its bounds.
pub(crate) fn elo_interval(score: Interval) -> Interval {
    Interval {
        value: elo(score.value),
        low: elo(score.low),
        high: elo(score.high),
    }
}

/// The ratio `Σy / Σx` of the pairs `(y, x)` of every game with its interval, the games as
/// clusters: the standard error is `√(Σ(y − R·x)² / (n − 1) / n) / x̄`. The bounds are NaN with
/// fewer than two games.
pub(crate) fn ratio(values: &[(f64, f64)]) -> Interval {
    let n = count(values.len());
    let (sum_y, sum_x) = values
        .iter()
        .fold((0.0, 0.0), |(y, x), (vy, vx)| (y + vy, x + vx));
    let ratio = sum_y / sum_x;
    let residuals: f64 = values.iter().map(|(y, x)| (y - ratio * x).powi(2)).sum();
    let error = (residuals / (n - 1.0) / n).sqrt() / (sum_x / n);
    around(ratio, error)
}

/// The mean of `values` with its interval `mean ± 1.96 · s / √n`, `s` the sample standard
/// deviation. The bounds are NaN with fewer than two values.
pub(crate) fn mean(values: &[f64]) -> Interval {
    let n = count(values.len());
    let mean = values.iter().sum::<f64>() / n;
    let squares: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
    around(mean, (squares / (n - 1.0)).sqrt() / n.sqrt())
}

/// `n` as a float, for the sizes of samples and charts, which stay far below `u32::MAX`.
pub(crate) fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// `value ± 1.96 · error`; NaN bounds when the error is not a number.
fn around(value: f64, error: f64) -> Interval {
    let error = if error.is_finite() { error } else { f64::NAN };
    Interval {
        value,
        low: value - Z95 * error,
        high: value + Z95 * error,
    }
}

/// The results of one match.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MatchStats {
    /// The name of the match.
    pub(crate) match_name: String,
    /// The name of the configuration.
    pub(crate) configuration: String,
    /// The name of the opponent.
    pub(crate) opponent: String,
    /// The games measured, won, drawn and lost by the configuration.
    pub(crate) record: [u32; 3],
    /// The pentanomial counts.
    pub(crate) pentanomial: Pentanomial,
    /// The rounds left out, with one game.
    pub(crate) left_out: u32,
    /// The score of the configuration.
    pub(crate) score: Interval,
    /// The Elo of the configuration against the opponent.
    pub(crate) elo: Interval,
    /// The sacrifices per move.
    pub(crate) sacrifice_rate: Interval,
    /// The attackers of the enemy king zone per move.
    pub(crate) king_pressure: Interval,
    /// The share of decisive games.
    pub(crate) decisiveness: Interval,
    /// The plies per game.
    pub(crate) length: Interval,
}

/// The results of the match `name` from its game rows `rows`.
///
/// # Errors
///
/// When the match has no game, no complete pair, or a round that does not pair.
pub(crate) fn match_stats(name: &str, rows: &[&GameRow]) -> Result<MatchStats> {
    let Some(first) = rows.first() else {
        bail!("{name} has no game in games.csv");
    };
    let (pentanomial, left_out) = pentanomial(rows).with_context(|| name.to_owned())?;
    let score = score(&pentanomial).with_context(|| name.to_owned())?;
    let per_move = |field: fn(&GameRow) -> u32| {
        let values: Vec<_> = rows
            .iter()
            .map(|row| (f64::from(field(row)), f64::from(row.counts.moves)))
            .collect();
        ratio(&values)
    };
    let decisive: Vec<f64> = rows
        .iter()
        .map(|row| {
            if row.outcome == Outcome::Draw {
                0.0
            } else {
                1.0
            }
        })
        .collect();
    let plies: Vec<f64> = rows.iter().map(|row| f64::from(row.counts.plies)).collect();
    let mut record = [0; 3];
    for row in rows {
        record[usize::from(2 - halves(row.outcome))] += 1;
    }
    Ok(MatchStats {
        match_name: name.to_owned(),
        configuration: first.configuration.clone(),
        opponent: first.opponent.clone(),
        record,
        pentanomial,
        left_out,
        score,
        elo: elo_interval(score),
        sacrifice_rate: per_move(|row| row.counts.sacrifices),
        king_pressure: per_move(|row| row.counts.attackers),
        decisiveness: mean(&decisive),
        length: mean(&plies),
    })
}

/// `stats.csv` of `stats`.
pub(crate) fn stats_csv(stats: &[MatchStats]) -> String {
    let mut csv = format!("{STATS_HEADER}\n");
    for row in stats {
        let p = row.pentanomial;
        let pairs: u32 = p.iter().sum();
        // Invariant: writing to a `String` cannot fail.
        write!(
            csv,
            "{},{},{},{pairs},{},{},{},{},{},{}",
            row.match_name,
            row.configuration,
            row.opponent,
            row.left_out,
            p[0],
            p[1],
            p[2],
            p[3],
            p[4]
        )
        .expect("writing to a String");
        for interval in [
            row.score,
            row.elo,
            row.sacrifice_rate,
            row.king_pressure,
            row.decisiveness,
            row.length,
        ] {
            write!(
                csv,
                ",{:.6},{:.6},{:.6}",
                interval.value, interval.low, interval.high
            )
            .expect("writing to a String");
        }
        csv.push('\n');
    }
    csv
}

/// Computes the results of every match of `plan` from `games.csv` in the directory `cwd` and
/// writes `stats.csv`, `report.html` and the charts next to it.
///
/// # Errors
///
/// When `games.csv` cannot be read, as before `metrics`, or a match has no result.
pub(crate) fn run(cwd: &Path, plan: &Plan) -> Result<()> {
    let directory = cwd.join(directory(&plan.experiment));
    let path = directory.join("games.csv");
    let text = std::fs::read_to_string(&path).with_context(|| {
        format!(
            "failed to read {}; run `beast-arena metrics` first",
            path.display()
        )
    })?;
    let rows = parse_games_csv(&text).with_context(|| format!("{}", path.display()))?;
    let stats = plan
        .matches
        .iter()
        .map(|game_match| {
            let games: Vec<&GameRow> = rows
                .iter()
                .filter(|row| row.match_name == game_match.name)
                .collect();
            match_stats(&game_match.name, &games)
        })
        .collect::<Result<Vec<_>>>()?;
    for row in &stats {
        let p = row.pentanomial;
        println!(
            "stats: {}: Elo {:.1} [{:.1}, {:.1}], pairs {p:?}, {} rounds left out",
            row.match_name, row.elo.value, row.elo.low, row.elo.high, row.left_out
        );
    }
    let charts = crate::report::charts(plan, &stats);
    let mut files = vec![
        ("stats.csv", stats_csv(&stats)),
        ("report.html", crate::report::html(plan, &stats, &charts)),
    ];
    files.extend(charts.iter().map(|(name, chart)| (*name, chart.to_svg())));
    for (name, text) in files {
        let path = directory.join(name);
        std::fs::write(&path, text)
            .with_context(|| format!("failed to write {}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::Counts;
    use beast_core::types::Color;

    /// Whether `actual` is `expected` to nine decimals.
    fn close(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 1e-9
    }

    /// Whether `interval` is `expected`, value, low and high, to nine decimals.
    fn interval_is(interval: Interval, expected: [f64; 3]) -> bool {
        close(interval.value, expected[0])
            && close(interval.low, expected[1])
            && close(interval.high, expected[2])
    }

    /// A game of round `round` of the match `m`, with the counts in order plies, moves,
    /// sacrifices, attackers.
    fn row(round: u32, color: Color, outcome: Outcome, counts: [u32; 4]) -> GameRow {
        let [plies, moves, sacrifices, attackers] = counts;
        GameRow {
            match_name: "m".to_owned(),
            configuration: "a".to_owned(),
            opponent: "b".to_owned(),
            round,
            color,
            outcome,
            counts: Counts {
                plies,
                moves,
                sacrifices,
                attackers,
            },
        }
    }

    /// The scores of known pentanomial counts, worked out by hand.
    #[test]
    fn known_scores() {
        let cases = [
            ([0, 1, 2, 1, 0], [0.5, 0.326_758_839, 0.673_241_161]),
            ([0, 0, 1, 3, 0], [0.6875, 0.581_411_888, 0.793_588_112]),
            ([1, 2, 3, 4, 10], [0.75, 0.615_807_973, 0.884_192_027]),
            ([0, 0, 5, 0, 0], [0.5, 0.5, 0.5]),
        ];
        for (counts, expected) in cases {
            let Ok(score) = score(&counts) else {
                panic!("{counts:?}");
            };
            assert!(
                [score.value, score.low, score.high]
                    .iter()
                    .zip(expected)
                    .all(|(a, e)| (a - e).abs() < 1e-9),
                "{counts:?}: {score:?}"
            );
        }
        assert!(score(&[0; 5]).is_err());
    }

    /// The Elo of a score, infinite at 0 and 1.
    #[test]
    fn known_elos() {
        assert!(close(elo(0.5), 0.0));
        assert_eq!(format!("{:.6}", elo(0.5)), "0.000000");
        assert!((elo(0.6875) - 136.969_072_329).abs() < 1e-6);
        assert!((elo(0.326_758_839) + 125.577_326_689).abs() < 1e-5);
        assert!((elo(0.75) - 190.848_501_888).abs() < 1e-6);
        let Ok(known) = score(&[0, 0, 1, 3, 0]) else {
            panic!("no score");
        };
        let interval = elo_interval(known);
        assert!(
            (interval.value - 136.969_072_329).abs() < 1e-6,
            "{interval:?}"
        );
        assert!((interval.low - 57.078_806_960).abs() < 1e-6, "{interval:?}");
        assert!(
            (interval.high - 233.944_178_836).abs() < 1e-6,
            "{interval:?}"
        );
        assert!(close(elo(0.25), -elo(0.75)));
        assert_eq!(elo(0.0), f64::NEG_INFINITY);
        assert_eq!(elo(1.0), f64::INFINITY);
    }

    /// The bounds of a score are kept in [0, 1], so a lopsided match has an infinite bound.
    #[test]
    fn bounded_scores() {
        let Ok(wide) = score(&[1, 0, 0, 0, 1]) else {
            panic!("no score");
        };
        assert_eq!((wide.value, wide.low, wide.high), (0.5, 0.0, 1.0));
        let Ok(all_won) = score(&[0, 0, 0, 0, 7]) else {
            panic!("no score");
        };
        assert_eq!((all_won.value, all_won.low, all_won.high), (1.0, 1.0, 1.0));
        assert_eq!(elo(all_won.low), f64::INFINITY);
    }

    /// Games pair by round; a round of one game is left out, a bad round refused.
    #[test]
    fn pairs_by_round() {
        let rows = [
            row(1, Color::White, Outcome::Win, [0; 4]),
            row(2, Color::White, Outcome::Draw, [0; 4]),
            row(1, Color::Black, Outcome::Draw, [0; 4]),
            row(3, Color::Black, Outcome::Loss, [0; 4]),
            row(2, Color::Black, Outcome::Loss, [0; 4]),
            row(4, Color::Black, Outcome::Win, [0; 4]),
            row(4, Color::White, Outcome::Win, [0; 4]),
        ];
        let refs: Vec<_> = rows.iter().collect();
        let (counts, left_out) = pentanomial(&refs).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!((counts, left_out), ([0, 1, 0, 1, 1], 1));
        let same = [
            row(1, Color::White, Outcome::Win, [0; 4]),
            row(1, Color::White, Outcome::Win, [0; 4]),
        ];
        let Err(error) = pentanomial(&same.iter().collect::<Vec<_>>()) else {
            panic!("paired two games with White");
        };
        assert!(format!("{error:#}").contains("same color"), "{error:#}");
        let three: Vec<_> = refs[..3].iter().chain(&refs[..1]).copied().collect();
        let Err(error) = pentanomial(&three) else {
            panic!("paired three games");
        };
        assert!(
            format!("{error:#}").contains("round 1 has 3 games"),
            "{error:#}"
        );
    }

    /// A ratio over games and a mean over games, worked out by hand.
    #[test]
    fn known_metric_intervals() {
        let sacrifices = ratio(&[(1.0, 20.0), (2.0, 30.0), (0.0, 10.0)]);
        assert!(interval_is(
            sacrifices,
            [0.05, 0.021_709_836_809_708, 0.078_290_163_190_292]
        ));
        let plies = mean(&[40.0, 61.0, 20.0]);
        assert!(interval_is(
            plies,
            [40.333_333_333_333, 17.133_099_618_035, 63.533_567_048_631]
        ));
        let equal = mean(&[3.0, 3.0]);
        assert_eq!((equal.low, equal.high), (3.0, 3.0));
        let one = mean(&[3.0]);
        assert!(close(one.value, 3.0) && one.low.is_nan() && one.high.is_nan());
        let one = ratio(&[(1.0, 4.0)]);
        assert!(close(one.value, 0.25) && one.low.is_nan());
    }

    /// The results of a match and their row in `stats.csv`.
    #[test]
    fn match_row() {
        let rows = [
            row(1, Color::White, Outcome::Win, [40, 20, 1, 10]),
            row(1, Color::Black, Outcome::Draw, [61, 30, 2, 5]),
            row(2, Color::White, Outcome::Loss, [20, 10, 0, 0]),
        ];
        let refs: Vec<_> = rows.iter().collect();
        let stats = match_stats("m", &refs).unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!((stats.pentanomial, stats.left_out), ([0, 0, 0, 1, 0], 1));
        assert_eq!(stats.record, [1, 1, 1]);
        assert_eq!(
            (stats.score.value, stats.score.low, stats.score.high),
            (0.75, 0.75, 0.75)
        );
        assert!(close(stats.elo.value, elo(0.75)));
        assert!(close(stats.sacrifice_rate.value, 0.05));
        assert!(close(stats.king_pressure.value, 0.25));
        assert!(close(stats.decisiveness.value, 2.0 / 3.0));
        assert!(close(stats.length.value, 121.0 / 3.0));
        let csv = stats_csv(&[stats]);
        let Some((header, line)) = csv.trim_end().split_once('\n') else {
            panic!("{csv}");
        };
        assert_eq!(header, STATS_HEADER);
        assert_eq!(header.split(',').count(), line.split(',').count());
        assert!(
            line.starts_with("m,a,b,1,1,0,0,0,1,0,0.750000,0.750000,0.750000,190.848502,"),
            "{line}"
        );
        assert!(line.contains(",0.050000,0.021710,0.078290,"), "{line}");
        let Err(error) = match_stats("m", &[]) else {
            panic!("a match without games");
        };
        assert!(format!("{error:#}").contains("no game"), "{error:#}");
        let Err(error) = match_stats("m", &refs[2..]) else {
            panic!("a match without pairs");
        };
        assert!(
            format!("{error:#}").contains("no complete pair"),
            "{error:#}"
        );
    }

    /// Infinite bounds are written as `inf` and `-inf`.
    #[test]
    fn infinite_elo_in_csv() {
        let rows = [
            row(1, Color::White, Outcome::Loss, [10, 5, 0, 0]),
            row(1, Color::Black, Outcome::Loss, [10, 5, 0, 0]),
        ];
        let stats =
            match_stats("m", &rows.iter().collect::<Vec<_>>()).unwrap_or_else(|e| panic!("{e:#}"));
        assert!(close(stats.decisiveness.value, 1.0));
        assert_eq!(stats.record, [0, 0, 2]);
        let csv = stats_csv(&[stats]);
        assert!(
            csv.contains(",0.000000,0.000000,0.000000,-inf,-inf,-inf,"),
            "{csv}"
        );
    }

    /// `stats` reads `games.csv` and writes `stats.csv` and the charts, each match from its
    /// own games; without `games.csv` it names the stage to run first.
    #[test]
    fn stats_writes_its_files() {
        let cwd = std::env::temp_dir().join(format!("beast-arena-stats-{}", std::process::id()));
        if cwd.exists() {
            std::fs::remove_dir_all(&cwd).unwrap_or_else(|e| panic!("{e}"));
        }
        let small = crate::experiment::Experiment::parse(crate::experiment::tests::SMALL)
            .unwrap_or_else(|e| panic!("{e:#}"));
        let mut plan = crate::plan::plan(&small).0;
        plan.matches.truncate(2);
        let Err(error) = run(&cwd, &plan) else {
            panic!("ran without games.csv");
        };
        assert!(
            format!("{error:#}").contains("run `beast-arena metrics` first"),
            "{error:#}"
        );
        let game = |name: &str, round, color, outcome| GameRow {
            match_name: name.to_owned(),
            ..row(round, color, outcome, [10, 5, 0, 1])
        };
        let rows = [
            game("max-vs-neutral", 1, Color::White, Outcome::Win),
            game("max-vs-neutral", 1, Color::Black, Outcome::Win),
            game("max-vs-sf", 1, Color::White, Outcome::Loss),
            game("max-vs-sf", 1, Color::Black, Outcome::Draw),
        ];
        let directory = cwd.join(directory("small"));
        std::fs::create_dir_all(&directory).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            directory.join("games.csv"),
            crate::metrics::games_csv(&rows),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        run(&cwd, &plan).unwrap_or_else(|e| panic!("{e:#}"));
        let csv =
            std::fs::read_to_string(directory.join("stats.csv")).unwrap_or_else(|e| panic!("{e}"));
        let lines: Vec<_> = csv.lines().collect();
        assert_eq!(lines.len(), 3, "{csv}");
        assert!(
            lines[1].starts_with("max-vs-neutral,a,b,1,0,0,0,0,0,1,"),
            "{csv}"
        );
        assert!(
            lines[2].starts_with("max-vs-sf,a,b,1,0,0,1,0,0,0,"),
            "{csv}"
        );
        for name in [
            "elo.svg",
            "sacrifice_rate.svg",
            "king_pressure.svg",
            "decisiveness.svg",
        ] {
            let svg =
                std::fs::read_to_string(directory.join(name)).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(svg.matches("<path class=\"bar").count(), 2, "{name}");
        }
        let report = std::fs::read_to_string(directory.join("report.html"))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(report.contains("Experiment small"), "{report}");
        std::fs::remove_dir_all(&cwd).unwrap_or_else(|e| panic!("{e}"));
    }
}
