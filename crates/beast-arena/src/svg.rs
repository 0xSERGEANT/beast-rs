//! The charts of `beast-arena stats` as SVG (ADR 0063, ADR 0064): a title and a subtitle, rows
//! grouped under headings, a bar per row from a zero baseline with a rounded end and its 95%
//! interval as a whisker, banded rows, a faint grid, and a column with the value and its interval.
//! Every color is a variable of the light or the dark theme.

use std::fmt::Write as _;

use crate::stats::{Interval, count};

/// The width of the plot area, in pixels.
const PLOT: f64 = 420.0;
/// The height of one row: a bar and the air around it.
const ROW: f64 = 30.0;
/// The height of the heading of a group.
const HEADING: f64 = 28.0;
/// The thickness of a bar.
const BAR: f64 = 16.0;
/// The radius of the rounded end of a bar.
const RADIUS: f64 = 4.0;
/// The space above the rows, for the title and the subtitle.
const TOP: f64 = 66.0;
/// The space below the rows, for the tick labels.
const BOTTOM: f64 = 34.0;
/// The width of the column of values right of the plot.
const VALUES: f64 = 190.0;
/// The width of one character of a label, for the width of the label column.
const CHAR: f64 = 7.2;
/// The padding around the chart.
const PAD: f64 = 16.0;

/// The variables of the light theme: surfaces, inks, grid and the two bar colors.
pub(crate) const LIGHT: &str = "--surface:#ffffff;--page:#f4f5f7;--border:#e3e5e8;\
--text:#191919;--muted:#666666;--grid:#ececec;--axis:#8a8a8a;--band:#f7f8fa;--hover:#eaf2fc;\
--blue:#257de0;--orange:#f47230;--whisker:#191919;";

/// The variables of the dark theme, chosen for the dark surface rather than inverted.
pub(crate) const DARK: &str = "--surface:#191919;--page:#111111;--border:#2e2e2e;\
--text:#efefef;--muted:#9c9c9c;--grid:#2a2a2a;--axis:#6b6b6b;--band:#1f1f1f;--hover:#1f2a3a;\
--blue:#338ced;--orange:#e76624;--whisker:#efefef;";

/// The rules of a chart, in the variables of the theme around it.
pub(crate) const RULES: &str = ".chart text{font-family:system-ui,-apple-system,\"Segoe UI\",\
Roboto,sans-serif;font-size:12px;fill:var(--text)}\
.chart .surface{fill:var(--surface)}\
.chart .title{font-size:15px;font-weight:650}\
.chart .subtitle,.chart .tick,.chart .interval{fill:var(--muted)}\
.chart .heading{fill:var(--muted);font-size:11px;font-weight:650;letter-spacing:.06em}\
.chart .band{fill:var(--band)}.chart .stripe{fill:transparent}\
.chart .row:hover .band,.chart .row:hover .stripe{fill:var(--hover)}\
.chart .grid{stroke:var(--grid);stroke-width:1}\
.chart .axis{stroke:var(--axis);stroke-width:1.5}\
.chart .bar{fill:var(--blue)}.chart .bar.negative{fill:var(--orange)}\
.chart .ci{stroke:var(--whisker);stroke-width:1.5;stroke-linecap:round}\
.chart .value{font-weight:650;font-variant-numeric:tabular-nums}\
.chart .interval{font-variant-numeric:tabular-nums}";

/// How the bars of a chart are colored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Coloring {
    /// Every bar blue.
    Single,
    /// Blue above zero, orange below.
    BySign,
}

/// One bar: a label and a value with its interval.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bar {
    /// The label left of the bar.
    pub(crate) label: String,
    /// The text of the tooltip before the value.
    pub(crate) tip: String,
    /// The value and its interval; an infinite value or bound runs to the edge of the plot, and an
    /// interval without a finite bound has no whisker. The bounds are numbers together or NaN
    /// together, as `stats` computes them.
    pub(crate) interval: Interval,
}

/// A group of bars, under a heading when it has one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    /// The heading above the bars.
    pub(crate) heading: Option<String>,
    /// The bars, top to bottom.
    pub(crate) bars: Vec<Bar>,
}

/// A chart of grouped bars.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Chart {
    /// The title.
    pub(crate) title: String,
    /// The line below the title.
    pub(crate) subtitle: String,
    /// The decimals of the values.
    pub(crate) digits: usize,
    /// How the bars are colored.
    pub(crate) coloring: Coloring,
    /// The groups, top to bottom.
    pub(crate) groups: Vec<Group>,
}

impl Chart {
    /// The chart as a standalone SVG file: its own colors, light or dark by the
    /// `prefers-color-scheme` of the reader, a fixed size, and a native tooltip per bar.
    pub(crate) fn to_svg(&self) -> String {
        let (width, height) = self.size();
        let style =
            format!("svg{{{LIGHT}}}@media (prefers-color-scheme: dark){{svg{{{DARK}}}}}{RULES}");
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"chart\" width=\"{width}\" \
             height=\"{height}\" viewBox=\"0 0 {width} {height}\" role=\"img\" \
             aria-label=\"{label}\">\n<title>{label}</title>\n<style>{style}</style>\n{}</svg>\n",
            self.body(true),
            label = escape(&self.title)
        )
    }

    /// The chart for a page that holds it inline: no colors of its own, so it takes those of the
    /// page, a width that follows the page, and the tooltip text in `data-tip` instead of a
    /// native tooltip.
    pub(crate) fn to_inline_svg(&self) -> String {
        let (width, height) = self.size();
        format!(
            "<svg class=\"chart\" viewBox=\"0 0 {width} {height}\" role=\"img\" \
             aria-label=\"{}\">\n{}</svg>\n",
            escape(&self.title),
            self.body(false)
        )
    }

    /// The width of the label column.
    fn label_width(&self) -> f64 {
        let longest = self
            .groups
            .iter()
            .flat_map(|group| group.bars.iter().map(|bar| bar.label.chars().count()))
            .max();
        (count(longest.unwrap_or(0)) * CHAR + 20.0).max(110.0)
    }

    /// The height of the rows and headings.
    fn rows_height(&self) -> f64 {
        self.groups
            .iter()
            .map(|group| {
                let heading = if group.heading.is_some() {
                    HEADING
                } else {
                    0.0
                };
                heading + count(group.bars.len()) * ROW
            })
            .sum()
    }

    /// The width and height of the chart.
    fn size(&self) -> (f64, f64) {
        let width = PAD + self.label_width() + PLOT + VALUES + PAD;
        let height = TOP + self.rows_height() + BOTTOM;
        (width, height)
    }

    /// Every element of the chart; with `titles`, a native tooltip per bar.
    fn body(&self, titles: bool) -> String {
        let (width, height) = self.size();
        let left = PAD + self.label_width();
        let bars: Vec<&Bar> = self.groups.iter().flat_map(|group| &group.bars).collect();
        let (low, high) = domain(&bars);
        let x = |value: f64| left + (value.clamp(low, high) - low) / (high - low) * PLOT;
        let bottom = TOP + self.rows_height();
        let mut svg = format!(
            "<rect class=\"surface\" width=\"{width}\" height=\"{height}\" rx=\"12\"/>\n\
             <text class=\"title\" x=\"{PAD}\" y=\"30\">{}</text>\n\
             <text class=\"subtitle\" x=\"{PAD}\" y=\"50\">{}</text>\n",
            escape(&self.title),
            escape(&self.subtitle)
        );
        let step = tick_step(low, high);
        let mut tick = (low / step).ceil() * step;
        while tick <= high + step * 1e-9 {
            let at = x(tick);
            // Invariant: writing to a `String` cannot fail, here and below.
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{at:.1}\" y1=\"{TOP}\" x2=\"{at:.1}\" y2=\"{bottom}\"/>\
                 <text class=\"tick\" x=\"{at:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{}</text>",
                bottom + 20.0,
                tick_label(tick, step)
            )
            .expect("writing to a String");
            tick += step;
        }
        let mut y = TOP;
        let mut index = 0;
        for group in &self.groups {
            if let Some(heading) = &group.heading {
                writeln!(
                    svg,
                    "<text class=\"heading\" x=\"{PAD}\" y=\"{:.1}\">{}</text>",
                    y + HEADING - 9.0,
                    escape(&heading.to_uppercase())
                )
                .expect("writing to a String");
                y += HEADING;
            }
            for bar in &group.bars {
                let row = Row {
                    index,
                    top: y,
                    left,
                    width,
                    titles,
                };
                svg.push_str(&self.row(bar, &row, &x));
                y += ROW;
                index += 1;
            }
        }
        let zero = x(0.0);
        writeln!(
            svg,
            "<line class=\"axis\" x1=\"{zero:.1}\" y1=\"{TOP}\" x2=\"{zero:.1}\" y2=\"{bottom}\"/>"
        )
        .expect("writing to a String");
        svg
    }

    /// The elements of `bar` in the row `row`, with `x` the position of a value.
    fn row(&self, bar: &Bar, row: &Row, x: &dyn Fn(f64) -> f64) -> String {
        let Interval { value, low, high } = bar.interval;
        let digits = self.digits;
        let (shown, shown_low, shown_high) = (
            number(value, digits),
            number(low, digits),
            number(high, digits),
        );
        let tip = escape(&format!("{}: {shown} [{shown_low}, {shown_high}]", bar.tip));
        let stripe = if row.index.is_multiple_of(2) {
            "band"
        } else {
            "stripe"
        };
        let top = row.top + (ROW - BAR) / 2.0;
        let middle = row.top + ROW / 2.0;
        let negative = self.coloring == Coloring::BySign && value < 0.0;
        let mut svg = format!(
            "<g class=\"row\" data-tip=\"{tip}\">{title}\
             <rect class=\"{stripe}\" x=\"{PAD}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{ROW}\" \
             rx=\"4\"/>\n<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\">{}</text>\n\
             <path class=\"bar{}\" d=\"{}\"/>\n",
            row.top,
            row.width - 2.0 * PAD,
            row.left - 12.0,
            middle + 4.0,
            escape(&bar.label),
            if negative { " negative" } else { "" },
            bar_path(x(0.0), x(value), top),
            title = if row.titles {
                format!("<title>{tip}</title>")
            } else {
                String::new()
            },
        );
        if low.is_finite() || high.is_finite() {
            let (from, to) = (x(low), x(high));
            writeln!(
                svg,
                "<line class=\"ci\" x1=\"{from:.1}\" y1=\"{middle:.1}\" x2=\"{to:.1}\" y2=\"{middle:.1}\"/>\
                 <line class=\"ci\" x1=\"{from:.1}\" y1=\"{:.1}\" x2=\"{from:.1}\" y2=\"{:.1}\"/>\
                 <line class=\"ci\" x1=\"{to:.1}\" y1=\"{:.1}\" x2=\"{to:.1}\" y2=\"{:.1}\"/>",
                middle - 4.0,
                middle + 4.0,
                middle - 4.0,
                middle + 4.0
            )
            .expect("writing to a String");
        }
        writeln!(
            svg,
            "<text x=\"{:.1}\" y=\"{:.1}\"><tspan class=\"value\">{shown}</tspan>\
             <tspan class=\"interval\" dx=\"8\">[{shown_low}, {shown_high}]</tspan></text></g>",
            row.left + PLOT + 16.0,
            middle + 4.0
        )
        .expect("writing to a String");
        svg
    }
}

/// Where a row goes in its chart.
struct Row {
    /// The place of the row in the chart, 0 first, for the banding.
    index: usize,
    /// The top of the row.
    top: f64,
    /// The left edge of the plot.
    left: f64,
    /// The width of the chart.
    width: f64,
    /// Whether the row has a native tooltip.
    titles: bool,
}

/// The range of the axis: zero and every finite value and bound, as far below zero as above it
/// when a value is minus infinity and the other way round for plus infinity, with a twentieth of
/// air on each side that has data.
fn domain(bars: &[&Bar]) -> (f64, f64) {
    let finite = bars
        .iter()
        .flat_map(|bar| [bar.interval.value, bar.interval.low, bar.interval.high])
        .filter(|value| value.is_finite());
    let (low, high) = finite.fold((0.0_f64, 0.0_f64), |(low, high), v| {
        (low.min(v), high.max(v))
    });
    let values = || bars.iter().map(|bar| bar.interval.value);
    let low = if values().any(|v| v == f64::NEG_INFINITY) {
        low.min(-high.abs().max(1.0))
    } else {
        low
    };
    let high = if values().any(|v| v == f64::INFINITY) {
        high.max(low.abs().max(1.0))
    } else {
        high
    };
    let (low, high) = if high - low > 0.0 {
        (low, high)
    } else {
        (low, low + 1.0)
    };
    let air = (high - low) / 20.0;
    (
        if low < 0.0 { low - air } else { low },
        if high > 0.0 { high + air } else { high },
    )
}

/// The step between ticks: 1, 2 or 5 times a power of ten, for about five ticks.
fn tick_step(low: f64, high: f64) -> f64 {
    let raw = (high - low) / 5.0;
    let power = 10_f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * power)
        .find(|step| *step >= raw);
    step.unwrap_or(10.0 * power)
}

/// The label of the tick `tick` with ticks `step` apart: as many decimals as the step needs.
fn tick_label(tick: f64, step: f64) -> String {
    let mut decimals = 0;
    let mut scaled = step;
    while scaled < 1.0 - 1e-9 && decimals < 12 {
        scaled *= 10.0;
        decimals += 1;
    }
    let tick = if tick.abs() < step * 1e-9 { 0.0 } else { tick };
    format!("{tick:.decimals$}")
}

/// `value` to `digits` decimals, `inf`, `-inf` or `NaN` as such, and zero without a sign.
pub(crate) fn number(value: f64, digits: usize) -> String {
    // Adding zero turns -0, the Elo of an even score, into 0 and leaves every other value.
    let value = value + 0.0;
    format!("{value:.digits$}")
}

/// The outline of a bar from `zero` to `end` with its top at `top`: square at the baseline and
/// rounded at its end.
fn bar_path(zero: f64, end: f64, top: f64) -> String {
    let bottom = top + BAR;
    let length = (end - zero).abs();
    if length < RADIUS {
        let from = zero.min(end);
        return format!("M{from:.1},{top:.1}h{length:.1}v{BAR}h-{length:.1}Z");
    }
    let toward = if end >= zero { 1.0 } else { -1.0 };
    let corner = end - toward * RADIUS;
    format!(
        "M{zero:.1},{top:.1}H{corner:.1}Q{end:.1},{top:.1} {end:.1},{:.1}V{:.1}Q{end:.1},{bottom:.1} \
         {corner:.1},{bottom:.1}H{zero:.1}Z",
        top + RADIUS,
        bottom - RADIUS
    )
}

/// `text` with `&`, `<`, `>` and `"` escaped for SVG and HTML.
pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar of `label` at `value` within `low` and `high`.
    fn bar(label: &str, value: f64, low: f64, high: f64) -> Bar {
        Bar {
            label: label.to_owned(),
            tip: format!("{label} tip"),
            interval: Interval { value, low, high },
        }
    }

    /// A chart of one group of `bars` with one decimal, colored by sign.
    fn chart(bars: Vec<Bar>) -> Chart {
        Chart {
            title: "Elo <test> & more".to_owned(),
            subtitle: "95% interval".to_owned(),
            digits: 1,
            coloring: Coloring::BySign,
            groups: vec![Group {
                heading: None,
                bars,
            }],
        }
    }

    /// Every bar has its label, its value and interval, its tooltip and its whisker, in order,
    /// and a negative Elo is orange.
    #[test]
    fn bars_with_labels_and_whiskers() {
        let svg = chart(vec![
            bar("a", 12.0, 2.0, 22.0),
            bar("b", -30.0, -50.0, -10.0),
        ])
        .to_svg();
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"chart\""));
        assert!(svg.ends_with("</svg>\n"));
        assert!(svg.contains("<title>Elo &lt;test&gt; &amp; more</title>"));
        assert!(svg.contains(">95% interval</text>"));
        assert_eq!(svg.matches("<path class=\"bar\"").count(), 1);
        assert_eq!(svg.matches("<path class=\"bar negative\"").count(), 1);
        assert_eq!(svg.matches("class=\"ci\"").count(), 6);
        assert!(svg.contains("<title>a tip: 12.0 [2.0, 22.0]</title>"));
        assert!(svg.contains("data-tip=\"b tip: -30.0 [-50.0, -10.0]\""));
        assert!(svg.contains(
            "<tspan class=\"value\">-30.0</tspan><tspan class=\"interval\" dx=\"8\">[-50.0, -10.0]</tspan>"
        ));
        let a = svg.find(">a</text>").unwrap_or(usize::MAX);
        let b = svg.find(">b</text>").unwrap_or(0);
        assert!(a < b);
    }

    /// A chart colored as one series has no orange bar.
    #[test]
    fn single_coloring() {
        let mut single = chart(vec![bar("a", -0.5, -1.0, 0.0)]);
        single.coloring = Coloring::Single;
        assert!(!single.to_svg().contains("class=\"bar negative\""));
    }

    /// The standalone chart carries both themes, dark by the preference of the reader; the
    /// inline chart carries none and no native tooltip.
    #[test]
    fn themes() {
        let chart = chart(vec![bar("a", 1.0, 0.5, 1.5)]);
        let standalone = chart.to_svg();
        assert!(standalone.contains(&format!("svg{{{LIGHT}}}")));
        assert!(standalone.contains(&format!(
            "@media (prefers-color-scheme: dark){{svg{{{DARK}}}}}"
        )));
        assert!(standalone.contains(RULES));
        for theme in [LIGHT, DARK] {
            for variable in ["--surface:", "--text:", "--blue:", "--orange:", "--grid:"] {
                assert!(theme.contains(variable), "{variable}");
            }
        }
        assert!(LIGHT.contains("--surface:#ffffff") && DARK.contains("--surface:#191919"));
        let inline = chart.to_inline_svg();
        assert!(
            inline.starts_with("<svg class=\"chart\" viewBox="),
            "{inline}"
        );
        assert!(!inline.contains("<style>") && !inline.contains("<title>"));
        assert!(inline.contains("data-tip=\"a tip: 1.0 [0.5, 1.5]\""));
    }

    /// Groups have their headings above their rows, and every row of a chart is the same
    /// height, banded every other row.
    #[test]
    fn groups_and_bands() {
        let grouped = Chart {
            groups: vec![
                Group {
                    heading: Some("vs stockfish-1320".to_owned()),
                    bars: vec![bar("level-0", 1.0, 0.0, 2.0), bar("level-1", 2.0, 1.0, 3.0)],
                },
                Group {
                    heading: Some("vs stockfish-1600".to_owned()),
                    bars: vec![bar("level-0", 1.0, 0.0, 2.0)],
                },
            ],
            ..chart(Vec::new())
        };
        let svg = grouped.to_svg();
        let first = svg.find(">VS STOCKFISH-1320</text>").unwrap_or(usize::MAX);
        let second = svg.find(">VS STOCKFISH-1600</text>").unwrap_or(0);
        let row = svg.find(">level-1</text>").unwrap_or(usize::MAX);
        assert!(first < row && row < second);
        assert_eq!(svg.matches("<rect class=\"band\"").count(), 2);
        assert_eq!(svg.matches("<rect class=\"stripe\"").count(), 1);
        let (_, height) = grouped.size();
        assert!((height - (TOP + 2.0 * HEADING + 3.0 * ROW + BOTTOM)).abs() < 1e-9);
        let (_, flat) = chart(vec![bar("a", 1.0, 0.0, 2.0)]).size();
        assert!((flat - (TOP + ROW + BOTTOM)).abs() < 1e-9);
    }

    /// The label column fits the longest label, and never narrower than 110 pixels.
    #[test]
    fn label_column() {
        let short = chart(vec![bar("a", 1.0, 0.0, 2.0)]);
        assert!((short.label_width() - 110.0).abs() < 1e-9);
        let long = chart(vec![bar(&"x".repeat(30), 1.0, 0.0, 2.0)]);
        assert!((long.label_width() - (30.0 * CHAR + 20.0)).abs() < 1e-9);
    }

    /// The axis spans zero and every finite value with a twentieth of air, ticks 1, 2 or 5
    /// times a power of ten apart.
    #[test]
    fn axis_and_ticks() {
        let domain_of = |bars: &[Bar]| domain(&bars.iter().collect::<Vec<_>>());
        assert_eq!(domain_of(&[bar("a", 10.0, 0.0, 20.0)]), (0.0, 21.0));
        assert_eq!(domain_of(&[bar("a", -10.0, -20.0, 0.0)]), (-21.0, 0.0));
        assert_eq!(domain_of(&[bar("a", 0.0, 0.0, 0.0)]), (0.0, 1.05));
        let infinite = domain_of(&[bar("a", f64::INFINITY, 10.0, f64::INFINITY)]);
        assert_eq!(infinite, (0.0, 10.5));
        assert_eq!(domain_of(&[bar("a", 2.0, f64::NAN, f64::NAN)]), (0.0, 2.1));
        let both = [
            bar("a", f64::NEG_INFINITY, f64::NEG_INFINITY, 5.0),
            bar("b", 3.0, 1.0, 5.0),
        ];
        assert_eq!(domain_of(&both), (-5.5, 5.5));
        assert_eq!(
            domain_of(&[bar("a", f64::INFINITY, 1.0, f64::INFINITY)]),
            (0.0, 1.05)
        );
        assert!((tick_step(0.0, 21.0) - 5.0).abs() < 1e-12);
        assert!((tick_step(-300.0, 300.0) - 200.0).abs() < 1e-9);
        assert!((tick_step(0.0, 0.08) - 0.02).abs() < 1e-12);
        assert_eq!(tick_label(0.04, 0.02), "0.04");
        assert_eq!(tick_label(200.0, 200.0), "200");
        assert_eq!(tick_label(1e-17, 0.02), "0.00");
        assert_eq!(number(-0.0, 1), "0.0");
        assert_eq!(number(-0.04, 1), "-0.0");
        assert_eq!(number(f64::NEG_INFINITY, 1), "-inf");
    }

    /// An infinite value runs to the edge with its label, and an interval that is not a number
    /// draws no whisker.
    #[test]
    fn infinite_and_missing_bounds() {
        let svg = chart(vec![
            bar("won", f64::INFINITY, f64::INFINITY, f64::INFINITY),
            bar("lost", f64::NEG_INFINITY, f64::NEG_INFINITY, 5.0),
            bar("one", 3.0, f64::NAN, f64::NAN),
        ])
        .to_svg();
        assert!(svg.contains(">inf</tspan>") && svg.contains(">-inf</tspan>"));
        assert!(svg.contains("<title>one tip: 3.0 [NaN, NaN]</title>"));
        assert_eq!(svg.matches("class=\"ci\"").count(), 3);
    }

    /// A bar is square at the baseline and rounded at its end, either way, and a short one is a
    /// plain box.
    #[test]
    fn bar_outlines() {
        assert_eq!(
            bar_path(100.0, 200.0, 10.0),
            "M100.0,10.0H196.0Q200.0,10.0 200.0,14.0V22.0Q200.0,26.0 196.0,26.0H100.0Z"
        );
        assert_eq!(
            bar_path(100.0, 50.0, 10.0),
            "M100.0,10.0H54.0Q50.0,10.0 50.0,14.0V22.0Q50.0,26.0 54.0,26.0H100.0Z"
        );
        assert_eq!(bar_path(100.0, 98.0, 10.0), "M98.0,10.0h2.0v16h-2.0Z");
    }
}
