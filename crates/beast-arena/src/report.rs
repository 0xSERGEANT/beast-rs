//! The charts and the report of `beast-arena stats` (ADR 0064): a chart per result, its rows
//! grouped by opponent, and `report.html`, one self-contained page with the plan, the charts and
//! a table of every match, in a light and a dark theme the reader switches.

use std::fmt::Write as _;

use crate::plan::Plan;
use crate::stats::{Interval, MatchStats};
use crate::svg::{Bar, Chart, Coloring, DARK, Group, LIGHT, RULES, escape, number};

/// One result drawn as a chart.
struct Metric {
    /// The file of the standalone chart.
    file: &'static str,
    /// The title of the chart.
    title: &'static str,
    /// The decimals of its values.
    digits: usize,
    /// How its bars are colored.
    coloring: Coloring,
    /// The result of a match.
    pick: fn(&MatchStats) -> Interval,
}

/// Every chart, the strength first and the four style metrics after it.
const METRICS: [Metric; 5] = [
    Metric {
        file: "elo.svg",
        title: "Strength: Elo against the opponent",
        digits: 1,
        coloring: Coloring::BySign,
        pick: |stats| stats.elo,
    },
    Metric {
        file: "sacrifice_rate.svg",
        title: "Sacrifices per move",
        digits: 4,
        coloring: Coloring::Single,
        pick: |stats| stats.sacrifice_rate,
    },
    Metric {
        file: "king_pressure.svg",
        title: "King pressure: attackers of the enemy king zone per move",
        digits: 3,
        coloring: Coloring::Single,
        pick: |stats| stats.king_pressure,
    },
    Metric {
        file: "decisiveness.svg",
        title: "Share of decisive games",
        digits: 3,
        coloring: Coloring::Single,
        pick: |stats| stats.decisiveness,
    },
    Metric {
        file: "length.svg",
        title: "Game length in plies",
        digits: 1,
        coloring: Coloring::Single,
        pick: |stats| stats.length,
    },
];

/// The opponents of `stats` in the order they first appear.
fn opponents(stats: &[MatchStats]) -> Vec<&str> {
    let mut opponents: Vec<&str> = Vec::new();
    for row in stats {
        if !opponents.contains(&row.opponent.as_str()) {
            opponents.push(&row.opponent);
        }
    }
    opponents
}

/// The games of every match of `plan`.
fn games_per_match(plan: &Plan) -> u32 {
    plan.matches
        .first()
        .map_or(0, |game_match| game_match.games)
}

/// Every chart of the results `stats` of `plan`, with the file of its standalone SVG: the rows
/// labeled by configuration, under a heading per opponent when there are several.
pub(crate) fn charts(plan: &Plan, stats: &[MatchStats]) -> Vec<(&'static str, Chart)> {
    let opponents = opponents(stats);
    let against = match opponents[..] {
        [only] => format!("against {only}"),
        _ => "by opponent".to_owned(),
    };
    let subtitle = format!(
        "{} · 95% interval · {} games per match {against}",
        plan.experiment,
        games_per_match(plan)
    );
    METRICS
        .iter()
        .map(|metric| {
            let groups = opponents
                .iter()
                .map(|opponent| Group {
                    heading: (opponents.len() > 1).then(|| format!("against {opponent}")),
                    bars: stats
                        .iter()
                        .filter(|row| row.opponent == *opponent)
                        .map(|row| Bar {
                            label: row.configuration.clone(),
                            tip: format!("{} against {}", row.configuration, row.opponent),
                            interval: (metric.pick)(row),
                        })
                        .collect(),
                })
                .collect();
            let chart = Chart {
                title: metric.title.to_owned(),
                subtitle: subtitle.clone(),
                digits: metric.digits,
                coloring: metric.coloring,
                groups,
            };
            (metric.file, chart)
        })
        .collect()
}

/// The style of the report: both themes, the choice of the reader first, then the rules of the
/// page and of the charts.
fn style() -> String {
    format!(
        ":root{{{LIGHT}color-scheme:light}}\
         :root[data-theme=dark]{{{DARK}color-scheme:dark}}\
         @media (prefers-color-scheme: dark){{:root:not([data-theme=light]){{{DARK}color-scheme:dark}}}}\
         @media print{{:root,:root[data-theme=dark]{{{LIGHT}color-scheme:light}}.switch{{display:none}}}}\
         {RULES}{PAGE}"
    )
}

/// The rules of the page around the charts.
const PAGE: &str = "*{box-sizing:border-box}\
body{margin:0;background:var(--page);color:var(--text);\
font:14px/1.5 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif}\
main{max-width:1200px;margin:0 auto;padding:32px 24px 48px}\
.top{display:flex;justify-content:space-between;align-items:flex-start;gap:16px;flex-wrap:wrap}\
.eyebrow{color:var(--muted);font-size:12px;font-weight:650;letter-spacing:.08em;margin:0}\
h1{font-size:28px;line-height:1.2;margin:2px 0 6px}\
.lead{color:var(--muted);margin:0}\
.switch{display:inline-flex;gap:2px;border:1px solid var(--border);border-radius:999px;\
padding:3px;background:var(--surface)}\
.switch button{border:0;background:transparent;color:var(--muted);font:inherit;font-size:13px;\
padding:6px 14px;border-radius:999px;cursor:pointer}\
.switch button:hover{color:var(--text)}\
.switch button[aria-pressed=true]{background:var(--blue);color:#ffffff}\
.facts{display:grid;grid-template-columns:repeat(auto-fit,minmax(128px,1fr));gap:12px;\
margin:24px 0 0;padding:0}\
.fact{background:var(--surface);border:1px solid var(--border);border-radius:12px;\
padding:12px 16px;margin:0}\
.fact dt{color:var(--muted);font-size:12px}\
.fact dd{margin:2px 0 0;font-size:18px;font-weight:650;font-variant-numeric:tabular-nums;\
overflow-wrap:anywhere}\
section{margin-top:36px}\
h2{font-size:19px;margin:0 0 4px}\
.note{color:var(--muted);margin:0 0 14px;max-width:85ch}\
.card{margin:0;background:var(--surface);border:1px solid var(--border);border-radius:14px;\
overflow:hidden}\
.card .chart{display:block;width:100%;height:auto}\
.pair{display:grid;grid-template-columns:repeat(auto-fit,minmax(780px,1fr));gap:16px}\
.table{overflow-x:auto;background:var(--surface);border:1px solid var(--border);\
border-radius:14px}\
table{border-collapse:collapse;width:100%;font-variant-numeric:tabular-nums}\
th,td{padding:10px 12px;text-align:right;white-space:nowrap;\
border-bottom:1px solid var(--border);vertical-align:top}\
th{font-size:11px;color:var(--muted);font-weight:650;letter-spacing:.05em;\
text-transform:uppercase;background:var(--surface);white-space:normal;vertical-align:bottom}\
th:nth-child(-n+2),td:nth-child(-n+2){text-align:left}\
tbody tr:nth-child(even){background:var(--band)}\
tbody tr:hover{background:var(--hover)}\
tbody tr:last-child td{border-bottom:0}\
td small{display:block;color:var(--muted);font-size:11px}\
.marker{display:inline-block;width:9px;height:9px;border-radius:2px;margin-right:6px;\
background:var(--blue)}\
.marker.negative{background:var(--orange)}\
#tip{position:fixed;pointer-events:none;background:var(--text);color:var(--surface);\
padding:6px 10px;border-radius:8px;font-size:12px;box-shadow:0 6px 20px rgb(0 0 0/.25);\
z-index:10}\
footer{margin-top:40px;color:var(--muted);font-size:12px}";

/// The script of the page: the theme switch, remembered by the browser, and the tooltip that
/// follows the pointer over a bar.
const SCRIPT: &str = "(function(){\
var root=document.documentElement,key='beast-arena-theme';\
function set(theme){if(theme==='auto'){root.removeAttribute('data-theme');}\
else{root.setAttribute('data-theme',theme);}\
document.querySelectorAll('[data-set-theme]').forEach(function(button){\
button.setAttribute('aria-pressed',String(button.dataset.setTheme===theme));});\
try{localStorage.setItem(key,theme);}catch(e){}}\
var saved='auto';try{saved=localStorage.getItem(key)||'auto';}catch(e){}\
set(saved);\
document.querySelectorAll('[data-set-theme]').forEach(function(button){\
button.addEventListener('click',function(){set(button.dataset.setTheme);});});\
var tip=document.getElementById('tip');\
document.querySelectorAll('.chart .row').forEach(function(row){\
row.addEventListener('mousemove',function(event){tip.textContent=row.dataset.tip;\
tip.hidden=false;tip.style.left=(event.clientX+14)+'px';tip.style.top=(event.clientY+14)+'px';});\
row.addEventListener('mouseleave',function(){tip.hidden=true;});});\
})();";

/// `value` and, below it, its interval, as a cell of the table.
fn cell(interval: Interval, digits: usize) -> String {
    format!(
        "<td>{}<small>{} – {}</small></td>",
        number(interval.value, digits),
        number(interval.low, digits),
        number(interval.high, digits)
    )
}

/// The report of the results `stats` of `plan` with its `charts`, as one HTML page.
pub(crate) fn html(plan: &Plan, stats: &[MatchStats], charts: &[(&str, Chart)]) -> String {
    let name = escape(&plan.experiment);
    let games: u32 = plan.matches.iter().map(|game_match| game_match.games).sum();
    let mut page = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n\
         <title>Experiment {name} · beast-arena</title>\n<style>{}</style>\n</head>\n<body>\n\
         <main>\n<header class=\"top\">\n<div>\n<p class=\"eyebrow\">BEAST-ARENA REPORT</p>\n\
         <h1>Experiment {name}</h1>\n<p class=\"lead\">Research questions: {}</p>\n</div>\n\
         <div class=\"switch\" role=\"group\" aria-label=\"Theme\">\
         <button type=\"button\" data-set-theme=\"auto\" aria-pressed=\"true\">Auto</button>\
         <button type=\"button\" data-set-theme=\"light\" aria-pressed=\"false\">Light</button>\
         <button type=\"button\" data-set-theme=\"dark\" aria-pressed=\"false\">Dark</button>\
         </div>\n</header>\n<dl class=\"facts\">\n",
        style(),
        escape(&plan.question)
    );
    for (term, value) in [
        ("Matches", plan.matches.len().to_string()),
        ("Games per match", games_per_match(plan).to_string()),
        ("Games in all", games.to_string()),
        ("Positions", escape(&plan.positions).replace('/', "/<wbr>")),
        (
            "Time per move",
            format!("{} ms + {} ms margin", plan.movetime_ms, plan.timemargin_ms),
        ),
        ("Seed", plan.seed.to_string()),
        ("Games at once", plan.concurrency.to_string()),
    ] {
        // Invariant: writing to a `String` cannot fail, here and below.
        writeln!(
            page,
            "<div class=\"fact\"><dt>{term}</dt><dd>{value}</dd></div>"
        )
        .expect("writing to a String");
    }
    page.push_str("</dl>\n");
    let inline = |file: &str| {
        charts
            .iter()
            .find(|(name, _)| *name == file)
            .map_or_else(String::new, |(_, chart)| {
                format!(
                    "<figure class=\"card\">{}</figure>\n",
                    chart.to_inline_svg()
                )
            })
    };
    write!(
        page,
        "<section>\n<h2>Strength</h2>\n<p class=\"note\">The Elo of each configuration against \
         its opponent, from the pairs of games of each position with the colors swapped. A bar is \
         blue when the configuration is stronger and orange when it is weaker; the whisker is the \
         95% interval, and a whisker that crosses zero means no difference the games could \
         measure.</p>\n{}</section>\n\
         <section>\n<h2>Style</h2>\n<p class=\"note\">The style metrics of the moves of each \
         configuration, replayed from the games: how often it gives material away, how many of \
         its pieces attack the zone of the enemy king, how many games end with a winner, and how \
         long they last. Each whisker is the 95% interval over the games.</p>\n\
         <div class=\"pair\">\n{}{}{}{}</div>\n</section>\n",
        inline("elo.svg"),
        inline("sacrifice_rate.svg"),
        inline("king_pressure.svg"),
        inline("decisiveness.svg"),
        inline("length.svg")
    )
    .expect("writing to a String");
    page.push_str(&table(stats));
    write!(
        page,
        "<footer>Written by <code>beast-arena stats</code> \
         from <code>games.csv</code>; the same results are in <code>stats.csv</code>, and each \
         chart is also a file of its own.</footer>\n</main>\n<div id=\"tip\" hidden></div>\n\
         <script>{SCRIPT}</script>\n</body>\n</html>\n"
    )
    .expect("writing to a String");
    page
}

/// The section of the table: a row per match with its record, its pairs, and every result with
/// its interval.
fn table(stats: &[MatchStats]) -> String {
    let mut page = String::new();
    page.push_str(
        "<section>\n<h2>Every match</h2>\n<p class=\"note\">Won, drawn and lost are the games \
         of the configuration; the pairs are counted by their score, from both lost to both won. \
         Every value has its 95% interval below it.</p>\n<div class=\"table\">\n<table>\n\
         <thead><tr><th>Configuration</th><th>Opponent</th><th>Won · drawn · lost</th>\
         <th>Pairs LL · LD · DD/WL · WD · WW</th><th>Score</th><th>Elo</th>\
         <th>Sacrifices / move</th><th>King pressure</th><th>Decisive</th><th>Plies</th>\
         </tr></thead>\n<tbody>\n",
    );
    for row in stats {
        let [won, drawn, lost] = row.record;
        let pairs = row.pentanomial.map(|count| count.to_string()).join(" · ");
        let negative = if row.elo.value < 0.0 { " negative" } else { "" };
        writeln!(
            page,
            "<tr><td>{}</td><td>{}</td><td>{won} · {drawn} · {lost}</td><td>{pairs}</td>{}\
             <td><span class=\"marker{negative}\"></span>{}<small>{} – {}</small></td>{}{}{}{}</tr>",
            escape(&row.configuration),
            escape(&row.opponent),
            cell(row.score, 3),
            number(row.elo.value, 1),
            number(row.elo.low, 1),
            number(row.elo.high, 1),
            cell(row.sacrifice_rate, 4),
            cell(row.king_pressure, 3),
            cell(row.decisiveness, 3),
            cell(row.length, 1)
        )
        .expect("writing to a String");
    }
    page.push_str("</tbody>\n</table>\n</div>\n</section>\n");
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::experiment::Experiment;
    use crate::experiment::tests::{SMALL, experiment};

    /// The results of a match of `configuration` against `opponent` with Elo `elo`.
    fn result(configuration: &str, opponent: &str, elo: f64) -> MatchStats {
        let interval = |value: f64| Interval {
            value,
            low: value - 1.0,
            high: value + 1.0,
        };
        MatchStats {
            match_name: format!("{configuration}-vs-{opponent}"),
            configuration: configuration.to_owned(),
            opponent: opponent.to_owned(),
            record: [3, 2, 1],
            pentanomial: [0, 1, 1, 1, 0],
            left_out: 0,
            score: interval(0.5),
            elo: interval(elo),
            sacrifice_rate: interval(0.01),
            king_pressure: interval(0.6),
            decisiveness: interval(0.5),
            length: interval(150.0),
        }
    }

    /// The plan of the small experiment of the experiment tests.
    fn small() -> Plan {
        let small = Experiment::parse(SMALL).unwrap_or_else(|error| panic!("{error:#}"));
        crate::plan::plan(&small).0
    }

    /// With one opponent every chart has one group without a heading and names the opponent in
    /// its subtitle; the Elo chart alone is colored by sign.
    #[test]
    fn charts_against_one_opponent() {
        let e1 = crate::plan::plan(&experiment("e1.toml")).0;
        let stats = [
            result("level-0.25", "level-0", 12.0),
            result("level-1", "level-0", -40.0),
        ];
        let charts = charts(&e1, &stats);
        let files: Vec<_> = charts.iter().map(|(file, _)| *file).collect();
        assert_eq!(
            files,
            [
                "elo.svg",
                "sacrifice_rate.svg",
                "king_pressure.svg",
                "decisiveness.svg",
                "length.svg"
            ]
        );
        for (file, chart) in &charts {
            assert_eq!(
                chart.subtitle, "e1 · 95% interval · 2000 games per match against level-0",
                "{file}"
            );
            assert_eq!(chart.groups.len(), 1);
            assert_eq!(chart.groups[0].heading, None);
            let labels: Vec<_> = chart.groups[0]
                .bars
                .iter()
                .map(|b| b.label.as_str())
                .collect();
            assert_eq!(labels, ["level-0.25", "level-1"], "{file}");
            assert_eq!(chart.groups[0].bars[1].tip, "level-1 against level-0");
            let coloring = if *file == "elo.svg" {
                Coloring::BySign
            } else {
                Coloring::Single
            };
            assert_eq!(chart.coloring, coloring, "{file}");
        }
        assert!((charts[0].1.groups[0].bars[1].interval.value + 40.0).abs() < 1e-12);
        let firsts: Vec<f64> = charts
            .iter()
            .map(|(_, chart)| chart.groups[0].bars[0].interval.value)
            .collect();
        assert_eq!(firsts, [12.0, 0.01, 0.6, 0.5, 150.0]);
    }

    /// With several opponents the rows are grouped by opponent, in the order they appear.
    #[test]
    fn charts_by_opponent() {
        let stats = [
            result("level-0", "stockfish-1320", 1.0),
            result("level-0", "stockfish-1600", 2.0),
            result("level-1", "stockfish-1320", 3.0),
            result("level-1", "stockfish-1600", 4.0),
        ];
        let charts = charts(&small(), &stats);
        let (_, elo) = &charts[0];
        assert!(
            elo.subtitle.ends_with("4 games per match by opponent"),
            "{}",
            elo.subtitle
        );
        let headings: Vec<_> = elo.groups.iter().map(|g| g.heading.as_deref()).collect();
        assert_eq!(
            headings,
            [
                Some("against stockfish-1320"),
                Some("against stockfish-1600")
            ]
        );
        let values: Vec<Vec<f64>> = elo
            .groups
            .iter()
            .map(|g| g.bars.iter().map(|b| b.interval.value).collect())
            .collect();
        assert_eq!(values, [vec![1.0, 3.0], vec![2.0, 4.0]]);
    }

    /// The report holds the plan, both sections with every chart inline, a row per match, the
    /// theme switch and its script, and nothing it would load from elsewhere.
    #[test]
    fn report_page() {
        let mut plan = small();
        plan.positions = "xtask/data/sprt.epd".to_owned();
        let stats = [
            result("max", "neutral", 25.0),
            result("contempt", "sf", -60.0),
        ];
        let charts = charts(&plan, &stats);
        let page = html(&plan, &stats, &charts);
        assert!(page.starts_with("<!DOCTYPE html>\n<html lang=\"en\">"));
        assert!(page.ends_with("</html>\n"));
        for text in [
            "<title>Experiment small · beast-arena</title>",
            "<h1>Experiment small</h1>",
            "Research questions: RQ1",
            "<dt>Matches</dt><dd>4</dd>",
            "<dt>Games per match</dt><dd>4</dd>",
            "<dt>Games in all</dt><dd>16</dd>",
            "<dt>Positions</dt><dd>xtask/<wbr>data/<wbr>sprt.epd</dd>",
            "<dt>Time per move</dt><dd>50 ms + 100 ms margin</dd>",
            "<dt>Seed</dt><dd>7</dd>",
            "<h2>Strength</h2>",
            "<h2>Style</h2>",
            "<h2>Every match</h2>",
            "data-set-theme=\"auto\" aria-pressed=\"true\"",
            "data-set-theme=\"light\"",
            "data-set-theme=\"dark\"",
            "localStorage",
            "<div id=\"tip\" hidden></div>",
        ] {
            assert!(page.contains(text), "{text}");
        }
        assert_eq!(page.matches("<svg class=\"chart\"").count(), 5);
        assert_eq!(page.matches("<tr><td>").count(), 2);
        assert!(page.contains(
            "<tr><td>contempt</td><td>sf</td><td>3 · 2 · 1</td><td>0 · 1 · 1 · 1 · 0</td>"
        ));
        assert!(
            page.contains(
                "<span class=\"marker negative\"></span>-60.0<small>-61.0 – -59.0</small>"
            )
        );
        assert!(page.contains("<span class=\"marker\"></span>25.0"));
        let places: Vec<usize> = METRICS
            .iter()
            .map(|metric| {
                let text = format!(">{}</text>", metric.title);
                assert_eq!(page.matches(&text).count(), 1, "{text}");
                page.find(&text).unwrap_or(0)
            })
            .collect();
        assert!(
            places.windows(2).all(|pair| pair[0] < pair[1]),
            "{places:?}"
        );
        let strength = page.find("<h2>Strength</h2>").unwrap_or(usize::MAX);
        let style = page.find("<h2>Style</h2>").unwrap_or(0);
        let elo = page.find("Strength: Elo against the opponent").unwrap_or(0);
        assert!(strength < elo && elo < style);
        for external in ["http://", "https://", " src=", "<link", "@import", "url("] {
            assert!(!page.contains(external), "{external}");
        }
    }

    /// The page defines the light theme, the dark one on request and by preference unless light
    /// is chosen, and prints in light.
    #[test]
    fn report_themes() {
        let style = style();
        assert!(style.starts_with(&format!(":root{{{LIGHT}color-scheme:light}}")));
        assert!(style.contains(&format!(
            ":root[data-theme=dark]{{{DARK}color-scheme:dark}}"
        )));
        assert!(style.contains(&format!(
            "@media (prefers-color-scheme: dark){{:root:not([data-theme=light]){{{DARK}"
        )));
        assert!(style.contains(&format!(
            "@media print{{:root,:root[data-theme=dark]{{{LIGHT}"
        )));
        assert!(style.contains(RULES) && style.contains(PAGE));
    }
}
