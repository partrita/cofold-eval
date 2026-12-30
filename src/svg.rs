//! Dependency-free SVG report: forest plot, grouped DockQ bars and a rate table.
//!
//! Everything is drawn with plain SVG primitives and presentation attributes
//! (no `<style>` block, no external fonts or scripts) so the file renders the same
//! in browsers, VS Code, terminal viewers and GitHub READMEs.

use crate::json::JsonValue;
use crate::pyutil::py_round_int;
use crate::report::{fmt_num, fmt_p, fmt_pct};
use crate::vals::{f_opt, f_req, field, i_req, s_req, truthy};

pub const FONT_SANS: &str =
    "Inter, Segoe UI, system-ui, -apple-system, Helvetica Neue, Arial, sans-serif";
pub const FONT_MONO: &str =
    "ui-monospace, SFMono-Regular, Menlo, Consolas, Liberation Mono, monospace";

pub const W: f64 = 1080.0;
pub const PAD: f64 = 36.0;
pub const CONTENT_W: f64 = W - 2.0 * PAD;

const INK: &str = "#0f172a";
const MUTED: &str = "#64748b";
const FAINT: &str = "#94a3b8";
const LINE: &str = "#e2e8f0";
const PANEL: &str = "#f8fafc";
const COLOR_A: &str = "#2563eb";
const COLOR_B: &str = "#f97316";
const SIG: &str = "#059669";
const SIG_BG: &str = "#d1fae5";
const SIG_TEXT: &str = "#065f46";
const NEUTRAL: &str = "#94a3b8";
const NEUTRAL_BG: &str = "#e2e8f0";
const NEUTRAL_TEXT: &str = "#475569";

const THRESHOLD_STYLES: [(&str, f64, &str, &str); 3] = [
    ("acceptable", 0.23, "#f59e0b", "Acceptable"),
    ("medium", 0.49, "#3b82f6", "Medium"),
    ("high", 0.80, "#10b981", "High"),
];

fn esc(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            c => out.push(c),
        }
    }
    out
}

fn truncate(text: &str, limit: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_string();
    }
    let mut out: String = chars[..limit.saturating_sub(1)].iter().collect();
    out.push('…');
    out
}

struct Text {
    x: f64,
    y: f64,
    content: String,
    size: String,
    fill: String,
    weight: String,
    anchor: String,
    family: String,
    extra: String,
}

impl Text {
    fn done(self) -> String {
        let mut parts: Vec<String> = vec![
            format!("x=\"{:.1}\"", self.x),
            format!("y=\"{:.1}\"", self.y),
            format!("font-family=\"{}\"", esc(&self.family)),
            format!("font-size=\"{}\"", self.size),
            format!("font-weight=\"{}\"", self.weight),
            format!("fill=\"{}\"", self.fill),
        ];
        if self.anchor != "start" {
            parts.push(format!("text-anchor=\"{}\"", self.anchor));
        }
        if !self.extra.is_empty() {
            parts.push(self.extra);
        }
        format!("<text {}>{}</text>", parts.join(" "), esc(&self.content))
    }
    fn size(mut self, size: &str) -> Self {
        self.size = size.to_string();
        self
    }
    fn fill(mut self, color: &str) -> Self {
        self.fill = color.to_string();
        self
    }
    fn weight(mut self, weight: &str) -> Self {
        self.weight = weight.to_string();
        self
    }
    fn anchor(mut self, anchor: &str) -> Self {
        self.anchor = anchor.to_string();
        self
    }
    fn family(mut self, family: &str) -> Self {
        self.family = family.to_string();
        self
    }
    fn extra(mut self, extra: &str) -> Self {
        self.extra = extra.to_string();
        self
    }
}

fn text(x: f64, y: f64, content: &str) -> Text {
    Text {
        x,
        y,
        content: content.to_string(),
        size: "12".to_string(),
        fill: INK.to_string(),
        weight: "400".to_string(),
        anchor: "start".to_string(),
        family: FONT_SANS.to_string(),
        extra: String::new(),
    }
}

struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    fill: String,
    stroke: String,
    stroke_width: String,
    rx: String,
    extra: String,
}

impl Rect {
    fn fill(mut self, fill: &str) -> Self {
        self.fill = fill.to_string();
        self
    }
    fn stroke(mut self, stroke: &str) -> Self {
        self.stroke = stroke.to_string();
        self
    }
    fn stroke_width(mut self, width: &str) -> Self {
        self.stroke_width = width.to_string();
        self
    }
    fn rx(mut self, rx: &str) -> Self {
        self.rx = rx.to_string();
        self
    }
    fn extra(mut self, extra: &str) -> Self {
        self.extra = extra.to_string();
        self
    }
    fn done(self) -> String {
        let mut parts: Vec<String> = vec![
            format!("x=\"{:.1}\"", self.x),
            format!("y=\"{:.1}\"", self.y),
            format!("width=\"{:.1}\"", self.w.max(0.0)),
            format!("height=\"{:.1}\"", self.h.max(0.0)),
            format!("fill=\"{}\"", self.fill),
            format!("stroke=\"{}\"", self.stroke),
            format!("stroke-width=\"{}\"", self.stroke_width),
        ];
        if !self.rx.is_empty() && self.rx != "0" {
            parts.push(format!("rx=\"{}\"", self.rx));
        }
        if !self.extra.is_empty() {
            parts.push(self.extra);
        }
        format!("<rect {}/>", parts.join(" "))
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        x,
        y,
        w,
        h,
        fill: "none".to_string(),
        stroke: "none".to_string(),
        stroke_width: "1".to_string(),
        rx: String::new(),
        extra: String::new(),
    }
}

struct Line {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    stroke: String,
    width: String,
    dash: String,
    cap: String,
}

impl Line {
    fn stroke(mut self, color: &str) -> Self {
        self.stroke = color.to_string();
        self
    }
    fn width(mut self, width: &str) -> Self {
        self.width = width.to_string();
        self
    }
    fn dash(mut self, dash: &str) -> Self {
        self.dash = dash.to_string();
        self
    }
    fn cap(mut self, cap: &str) -> Self {
        self.cap = cap.to_string();
        self
    }
    fn done(self) -> String {
        let mut parts: Vec<String> = vec![
            format!("x1=\"{:.1}\"", self.x1),
            format!("y1=\"{:.1}\"", self.y1),
            format!("x2=\"{:.1}\"", self.x2),
            format!("y2=\"{:.1}\"", self.y2),
            format!("stroke=\"{}\"", self.stroke),
            format!("stroke-width=\"{}\"", self.width),
        ];
        if !self.dash.is_empty() {
            parts.push(format!("stroke-dasharray=\"{}\"", self.dash));
        }
        if !self.cap.is_empty() {
            parts.push(format!("stroke-linecap=\"{}\"", self.cap));
        }
        format!("<line {}/>", parts.join(" "))
    }
}

fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> Line {
    Line {
        x1,
        y1,
        x2,
        y2,
        stroke: LINE.to_string(),
        width: "1".to_string(),
        dash: String::new(),
        cap: String::new(),
    }
}

fn circle(cx: f64, cy: f64, r: &str, fill: &str, stroke: &str, stroke_width: &str) -> String {
    format!(
        "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>",
        cx, cy, r, fill, stroke, stroke_width
    )
}

fn delta_text(value: Option<f64>, digits: usize) -> String {
    fmt_num(value, digits, true)
}

fn ci_text(low: Option<f64>, high: Option<f64>, digits: usize) -> String {
    if low.is_none() || high.is_none() {
        return "n/a".to_string();
    }
    format!(
        "[{}, {}]",
        delta_text(low, digits),
        delta_text(high, digits)
    )
}

fn si(p: Option<f64>) -> String {
    fmt_p(p).replace('<', "< ").replace('>', "> ")
}

fn f1(value: f64) -> String {
    format!("{:.1}", value)
}

struct Row<'a> {
    kind: RowKind,
    label: String,
    n: i64,
    model_a: &'a JsonValue,
    model_b: &'a JsonValue,
    difference: &'a JsonValue,
    bold: bool,
    bar_label: String,
}

#[derive(PartialEq, Eq)]
enum RowKind {
    Row,
    Section,
}

/// Build a standalone SVG document from a `compare_files` result.
pub fn render_report_svg(result: &JsonValue) -> String {
    let summary = field(result, "summary");
    let diff = field(summary, "difference");
    let models = field(result, "models");
    let label_a = s_req(field(field(models, "a"), "label"));
    let label_b = s_req(field(field(models, "b"), "label"));
    let targets = field(result, "targets");
    let params = field(result, "parameters");
    let n = i_req(field(targets, "paired"));
    let alpha = f_req(field(params, "alpha"));

    let mut body: Vec<String> = Vec::new();
    let mut y: f64;

    // ---------------------------------------------------------------- header
    y = 54.0;
    body.push(
        text(PAD, y, "cofold-eval · paired benchmark report")
            .size("25")
            .weight("700")
            .done(),
    );
    y += 24.0;
    let subtitle = format!(
        "{} vs {}   ·   n = {} paired targets   ·   {} bootstrap resamples   ·   seed {}   ·   α = {}",
        truncate(label_a, 40),
        truncate(label_b, 40),
        n,
        crate::report::fmt_int_commas(i_req(field(params, "n_boot"))),
        i_req(field(params, "seed")),
        crate::pyutil::py_str_float(alpha)
    );
    body.push(text(PAD, y, &subtitle).size("12.5").fill(MUTED).done());

    // ----------------------------------------------------------------- cards
    y = 96.0;
    let card_h = 84.0;
    let gap = 16.0;
    let card_w = (CONTENT_W - 3.0 * gap) / 4.0;
    let stats_a = field(summary, "model_a");
    let stats_b = field(summary, "model_b");
    let significant = truthy(field(diff, "significant"));

    struct Card {
        label: String,
        value: String,
        sub: Option<String>,
        value_fill: &'static str,
    }
    let cards = [
        Card {
            label: format!("{} · mean DockQ", truncate(label_a, 24)),
            value: fmt_num(f_opt(field(stats_a, "mean")), 3, false),
            sub: Some(format!(
                "median {} · SD {} · n {}",
                fmt_num(f_opt(field(stats_a, "median")), 3, false),
                fmt_num(f_opt(field(stats_a, "std")), 3, false),
                i_req(field(stats_a, "n"))
            )),
            value_fill: INK,
        },
        Card {
            label: format!("{} · mean DockQ", truncate(label_b, 24)),
            value: fmt_num(f_opt(field(stats_b, "mean")), 3, false),
            sub: Some(format!(
                "median {} · SD {} · n {}",
                fmt_num(f_opt(field(stats_b, "median")), 3, false),
                fmt_num(f_opt(field(stats_b, "std")), 3, false),
                i_req(field(stats_b, "n"))
            )),
            value_fill: INK,
        },
        Card {
            label: "Δ mean (A − B)".to_string(),
            value: delta_text(f_opt(field(diff, "mean")), 4),
            sub: Some(format!(
                "95% CI {}",
                ci_text(
                    f_opt(field(diff, "ci_low")),
                    f_opt(field(diff, "ci_high")),
                    4
                )
            )),
            value_fill: if significant { SIG } else { INK },
        },
        Card {
            label: "Bootstrap p (two-sided)".to_string(),
            value: si(f_opt(field(diff, "p_value"))),
            sub: None,
            value_fill: if significant { SIG } else { INK },
        },
    ];
    for (idx, card) in cards.iter().enumerate() {
        let cx = PAD + idx as f64 * (card_w + gap);
        body.push(
            rect(cx, y, card_w, card_h)
                .fill(PANEL)
                .stroke(LINE)
                .stroke_width("1")
                .rx("10")
                .done(),
        );
        body.push(
            text(cx + 16.0, y + 24.0, &card.label)
                .size("11.5")
                .fill(MUTED)
                .weight("500")
                .done(),
        );
        let value_font = if card.value.chars().count() <= 8 {
            "22"
        } else {
            "19"
        };
        body.push(
            text(cx + 16.0, y + 56.0, &card.value)
                .size(value_font)
                .weight("700")
                .fill(card.value_fill)
                .done(),
        );
        if let Some(sub) = &card.sub {
            body.push(
                text(cx + 16.0, y + 73.0, sub)
                    .size("10.5")
                    .fill(MUTED)
                    .family(FONT_MONO)
                    .done(),
            );
        } else {
            let pill_text = format!(
                "{} · α = {}",
                if significant {
                    "significant"
                } else {
                    "not significant"
                },
                crate::pyutil::py_str_float(alpha)
            );
            let pill_w = pill_text.chars().count() as f64 * 5.9 + 20.0;
            body.push(
                rect(cx + 16.0, y + 60.0, pill_w, 19.0)
                    .fill(if significant { SIG_BG } else { NEUTRAL_BG })
                    .rx("9.5")
                    .done(),
            );
            body.push(
                text(cx + 16.0 + pill_w / 2.0, y + 73.0, &pill_text)
                    .size("10.5")
                    .weight("600")
                    .fill(if significant { SIG_TEXT } else { NEUTRAL_TEXT })
                    .anchor("middle")
                    .done(),
            );
        }
    }
    y += card_h;

    // ------------------------------------------------------- rows to display
    let mut rows: Vec<Row> = Vec::new();
    rows.push(Row {
        kind: RowKind::Row,
        label: "Overall (paired)".to_string(),
        n,
        model_a: stats_a,
        model_b: stats_b,
        difference: diff,
        bold: true,
        bar_label: "Overall".to_string(),
    });
    for bd in field(result, "breakdowns").as_array().unwrap() {
        let section_label = if s_req(field(bd, "kind")) == "group" {
            format!("By {}", s_req(field(bd, "column")))
        } else {
            format!("By CDR-H3 length ({})", s_req(field(bd, "column")))
        };
        rows.push(Row {
            kind: RowKind::Section,
            label: section_label,
            n: 0,
            model_a: stats_a,
            model_b: stats_b,
            difference: diff,
            bold: false,
            bar_label: String::new(),
        });
        for group in field(bd, "groups").as_array().unwrap() {
            let label = s_req(field(group, "label")).to_string();
            rows.push(Row {
                kind: RowKind::Row,
                bar_label: label.clone(),
                label,
                n: i_req(field(group, "n")),
                model_a: field(group, "model_a"),
                model_b: field(group, "model_b"),
                difference: field(group, "difference"),
                bold: false,
            });
        }
    }

    // ----------------------------------------------------------- forest plot
    y += 36.0;
    body.push(
        text(PAD, y, "Paired difference (A − B) with 95% bootstrap CI")
            .size("15.5")
            .weight("700")
            .done(),
    );
    y += 20.0;
    body.push(
        text(
            PAD,
            y,
            &format!(
                "Negative Δ ⇒ {} scores higher. Green = CI excludes 0 (significant at α = {}); grey = CI spans 0.",
                truncate(label_b, 28),
                crate::pyutil::py_str_float(alpha)
            ),
        )
        .size("11.5")
        .fill(MUTED)
        .done(),
    );
    y += 26.0;

    let plot_x0 = 330.0;
    let plot_x1 = 752.0;
    let mid = (plot_x0 + plot_x1) / 2.0;
    let half = (plot_x1 - plot_x0) / 2.0;
    let n_x = 296.0;
    let num_x = 772.0;
    let p_x = W - PAD;

    let header_y = y;
    body.push(
        text(PAD + 8.0, header_y, "Group")
            .size("10.5")
            .weight("600")
            .fill(MUTED)
            .done(),
    );
    body.push(
        text(n_x, header_y, "n")
            .size("10.5")
            .weight("600")
            .fill(MUTED)
            .anchor("end")
            .done(),
    );
    body.push(
        text(
            plot_x0,
            header_y,
            &format!("← {} better", truncate(label_b, 20)),
        )
        .size("10")
        .fill(MUTED)
        .done(),
    );
    body.push(
        text(
            plot_x1,
            header_y,
            &format!("{} better →", truncate(label_a, 20)),
        )
        .size("10")
        .fill(MUTED)
        .anchor("end")
        .done(),
    );
    body.push(
        text(num_x, header_y, "Δ [95% CI]")
            .size("10.5")
            .weight("600")
            .fill(MUTED)
            .done(),
    );
    body.push(
        text(p_x, header_y, "p")
            .size("10.5")
            .weight("600")
            .fill(MUTED)
            .anchor("end")
            .done(),
    );
    y += 8.0;
    body.push(line(PAD, y, W - PAD, y).stroke(LINE).width("1").done());
    y += 6.0;

    let mut abs_values: Vec<f64> = vec![0.01];
    for row in &rows {
        if row.kind != RowKind::Row {
            continue;
        }
        let d = row.difference;
        let ci_low = f_opt(field(d, "ci_low"));
        let mean = f_opt(field(d, "mean"));
        if let (Some(low), Some(high)) = (ci_low, f_opt(field(d, "ci_high"))) {
            abs_values.push(low.abs());
            abs_values.push(high.abs());
            if let Some(m) = mean {
                abs_values.push(m.abs());
            }
        } else if let Some(m) = mean {
            abs_values.push(m.abs());
        }
    }
    let lim = abs_values.iter().cloned().fold(f64::NEG_INFINITY, f64::max) * 1.12;
    let x_of = |value: f64| mid + (value / lim) * half;

    let forest_top = y;
    let row_h = 27.0;
    let section_h = 29.0;

    // vertical guide lines first (drawn underneath the rows)
    let guide_bottom_placeholder = body.len();
    body.push(String::new());
    for frac in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        let gx = mid + frac * half;
        if frac == 0.0 {
            body.push(
                line(gx, forest_top, gx, forest_top + 1.0)
                    .stroke(FAINT)
                    .width("1.2")
                    .dash("3 4")
                    .done(),
            );
        } else {
            body.push(
                line(gx, forest_top, gx, forest_top + 1.0)
                    .stroke(LINE)
                    .width("1")
                    .done(),
            );
        }
    }

    for row in &rows {
        if row.kind == RowKind::Section {
            let base = y + 19.0;
            body.push(
                text(PAD + 8.0, base, &row.label.to_uppercase())
                    .size("10.5")
                    .weight("700")
                    .fill(MUTED)
                    .extra("letter-spacing=\"0.06em\"")
                    .done(),
            );
            body.push(
                line(PAD, y + section_h - 3.0, W - PAD, y + section_h - 3.0)
                    .stroke(LINE)
                    .width("1")
                    .done(),
            );
            y += section_h;
            continue;
        }

        let base = y + 18.0;
        let cy = y + 13.5;
        let d = row.difference;
        let bold = row.bold;
        let label_weight = if bold { "700" } else { "400" };
        body.push(
            text(PAD + 8.0, base, &truncate(&row.label, 32))
                .size("12")
                .weight(label_weight)
                .done(),
        );
        body.push(
            text(n_x, base, &row.n.to_string())
                .size("11.5")
                .fill(MUTED)
                .anchor("end")
                .family(FONT_MONO)
                .done(),
        );

        let ci_low = f_opt(field(d, "ci_low"));
        let ci_high = f_opt(field(d, "ci_high"));
        let mean = f_opt(field(d, "mean"));
        let d_significant = truthy(field(d, "significant"));
        let num_text: String;
        if let (Some(low), Some(high)) = (ci_low, ci_high) {
            let color = if d_significant { SIG } else { NEUTRAL };
            let x_lo = x_of(low);
            let x_hi = x_of(high);
            body.push(
                line(x_lo, cy, x_hi, cy)
                    .stroke(color)
                    .width("2.6")
                    .cap("round")
                    .done(),
            );
            for edge in [x_lo, x_hi] {
                body.push(
                    line(edge, cy - 4.5, edge, cy + 4.5)
                        .stroke(color)
                        .width("2")
                        .done(),
                );
            }
            body.push(circle(
                x_of(mean.unwrap_or(0.0)),
                cy,
                "5.0",
                color,
                "#ffffff",
                "1.5",
            ));
            num_text = format!(
                "{} {}",
                delta_text(mean, 3),
                ci_text(Some(low), Some(high), 3)
            );
        } else {
            if let Some(m) = mean {
                body.push(circle(x_of(m), cy, "4.0", NEUTRAL, "#ffffff", "1.2"));
            }
            num_text = format!("{} n/a", delta_text(mean, 3));
        }
        body.push(
            text(num_x, base, &num_text)
                .size("11")
                .fill(INK)
                .family(FONT_MONO)
                .weight(if bold { "600" } else { "400" })
                .done(),
        );
        let p_value = f_opt(field(d, "p_value"));
        let p_text = match p_value {
            Some(p) => format!("p {}", si(Some(p))),
            None => "p n/a".to_string(),
        };
        body.push(
            text(p_x, base, &p_text)
                .size("11")
                .fill(if d_significant { INK } else { MUTED })
                .anchor("end")
                .family(FONT_MONO)
                .done(),
        );
        y += row_h;
    }

    let forest_bottom = y;
    let mut guides: Vec<String> = Vec::new();
    for frac in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        let gx = mid + frac * half;
        if frac == 0.0 {
            guides.push(
                line(gx, forest_top, gx, forest_bottom)
                    .stroke(FAINT)
                    .width("1.2")
                    .dash("3 4")
                    .done(),
            );
        } else {
            guides.push(
                line(gx, forest_top, gx, forest_bottom)
                    .stroke(LINE)
                    .width("1")
                    .done(),
            );
        }
    }
    body.splice(
        guide_bottom_placeholder..guide_bottom_placeholder + 6,
        guides,
    );

    // axis
    y += 6.0;
    let axis_y = y;
    body.push(
        line(plot_x0, axis_y, plot_x1, axis_y)
            .stroke("#cbd5e1")
            .width("1")
            .done(),
    );
    for (frac, tick) in [
        (-1.0, -lim),
        (-0.5, -lim / 2.0),
        (0.0, 0.0),
        (0.5, lim / 2.0),
        (1.0, lim),
    ] {
        let gx = mid + frac * half;
        body.push(
            line(gx, axis_y, gx, axis_y + 4.0)
                .stroke("#cbd5e1")
                .width("1")
                .done(),
        );
        let tick_label = if tick == 0.0 {
            "0".to_string()
        } else {
            delta_text(Some(tick), 3)
        };
        body.push(
            text(gx, axis_y + 17.0, &tick_label)
                .size("10")
                .fill(MUTED)
                .anchor("middle")
                .family(FONT_MONO)
                .done(),
        );
    }
    body.push(
        text(mid, axis_y + 32.0, "Δ DockQ (A − B)")
            .size("10.5")
            .fill(MUTED)
            .anchor("middle")
            .done(),
    );
    y = axis_y + 44.0;

    // ---------------------------------------------------------- grouped bars
    y += 18.0;
    body.push(
        text(PAD, y, "Mean DockQ by group")
            .size("15.5")
            .weight("700")
            .done(),
    );
    y += 19.0;
    body.push(
        text(
            PAD,
            y,
            "Paired targets only. Dashed lines mark the DockQ quality thresholds (Acceptable ≥ 0.23 · Medium ≥ 0.49 · High ≥ 0.80).",
        )
        .size("11.5")
        .fill(MUTED)
        .done(),
    );
    // legend (top-right): draw B first from the right edge, then A to its left
    let legend_y = y - 32.0;
    let legend_b = truncate(label_b, 20);
    let legend_a = truncate(label_a, 20);
    let mut lx = W - PAD;
    for (label, color) in [(&legend_b, COLOR_B), (&legend_a, COLOR_A)] {
        let tw = label.chars().count() as f64 * 6.8;
        body.push(
            text(lx, legend_y + 9.5, label)
                .size("11")
                .fill(INK)
                .anchor("end")
                .weight("500")
                .done(),
        );
        let sx = lx - tw - 8.0;
        body.push(rect(sx, legend_y, 11.0, 11.0).fill(color).rx("2.5").done());
        lx = sx - 22.0;
    }

    let chart_top = y + 20.0;
    let chart_h = 196.0;
    let chart_bottom = chart_top + chart_h;
    let chart_x0 = 72.0;
    let chart_x1 = 964.0;

    let y_of_score = |score: f64| chart_bottom - score.clamp(0.0, 1.0) * chart_h;

    for step in 0..6 {
        let value = step as f64 * 0.2;
        let gy = y_of_score(value);
        body.push(
            line(chart_x0, gy, chart_x1, gy)
                .stroke(if step == 0 { "#cbd5e1" } else { LINE })
                .width("1")
                .done(),
        );
        body.push(
            text(chart_x0 - 10.0, gy + 4.0, &format!("{:.1}", value))
                .size("10")
                .fill(MUTED)
                .anchor("end")
                .family(FONT_MONO)
                .done(),
        );
    }

    for (_key, value, color, name) in THRESHOLD_STYLES {
        let ty = y_of_score(value);
        body.push(
            line(chart_x0, ty, chart_x1, ty)
                .stroke(color)
                .width("1.3")
                .dash("5 4")
                .done(),
        );
        body.push(
            text(chart_x1 + 8.0, ty + 3.5, &format!("{} {:.2}", name, value))
                .size("10")
                .fill(color)
                .weight("600")
                .done(),
        );
    }

    let bar_rows: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::Row).collect();
    let count = bar_rows.len().max(1) as f64;
    let slot = (chart_x1 - chart_x0) / count;
    let bar_w = 36.0f64.min(slot * 0.26);
    let pair_gap = 6.0;

    for (idx, row) in bar_rows.iter().enumerate() {
        let center = chart_x0 + slot * (idx as f64 + 0.5);
        let mean_a = f_opt(field(row.model_a, "mean"));
        let mean_b = f_opt(field(row.model_b, "mean"));
        let mean_a_val = mean_a.unwrap_or(0.0);
        let mean_b_val = mean_b.unwrap_or(0.0);
        for (offset, value, color, present) in [
            (
                -(pair_gap / 2.0 + bar_w),
                mean_a_val,
                COLOR_A,
                mean_a.is_some(),
            ),
            (pair_gap / 2.0, mean_b_val, COLOR_B, mean_b.is_some()),
        ] {
            let bx = center + offset;
            let top = y_of_score(value);
            body.push(
                rect(bx, top, bar_w, chart_bottom - top)
                    .fill(color)
                    .rx("3")
                    .extra(&format!(
                        "fill-opacity=\"{}\"",
                        if present { "0.92" } else { "0.3" }
                    ))
                    .done(),
            );
            let label_text = format!("{:.3}", value);
            let label_w = label_text.chars().count() as f64 * 5.4 + 6.0;
            body.push(
                rect(bx + bar_w / 2.0 - label_w / 2.0, top - 14.5, label_w, 12.0)
                    .fill("#ffffff")
                    .rx("2")
                    .extra("fill-opacity=\"0.88\"")
                    .done(),
            );
            body.push(
                text(bx + bar_w / 2.0, top - 5.0, &label_text)
                    .size("9.5")
                    .fill(MUTED)
                    .anchor("middle")
                    .family(FONT_MONO)
                    .done(),
            );
        }
        body.push(
            text(center, chart_bottom + 18.0, &truncate(&row.bar_label, 16))
                .size("11.5")
                .fill(INK)
                .anchor("middle")
                .weight(if row.bold { "600" } else { "400" })
                .done(),
        );
    }
    y = chart_bottom + 38.0;

    // ----------------------------------------------------------- rate table
    y += 14.0;
    body.push(
        text(PAD, y, "Threshold success rates by group")
            .size("15.5")
            .weight("700")
            .done(),
    );
    y += 18.0;
    body.push(
        text(
            PAD,
            y,
            &format!(
                "A = {} · B = {} · rates are the share of paired targets at or above each DockQ threshold.",
                truncate(label_a, 30),
                truncate(label_b, 30)
            ),
        )
        .size("11.5")
        .fill(MUTED)
        .done(),
    );
    y += 16.0;

    let col_group = PAD + 8.0;
    let cols: [(&str, f64); 9] = [
        ("n", 262.0),
        ("A mean", 342.0),
        ("A ≥0.23", 418.0),
        ("A ≥0.49", 488.0),
        ("A ≥0.80", 558.0),
        ("B mean", 646.0),
        ("B ≥0.23", 722.0),
        ("B ≥0.49", 792.0),
        ("B ≥0.80", 862.0),
    ];
    let head_base = y + 16.0;
    body.push(
        text(col_group, head_base, "Group")
            .size("10.5")
            .weight("600")
            .fill(MUTED)
            .done(),
    );
    for (name, cx) in cols {
        body.push(
            text(cx, head_base, name)
                .size("10.5")
                .weight("600")
                .fill(MUTED)
                .anchor("end")
                .family(FONT_MONO)
                .done(),
        );
    }
    y += 24.0;
    body.push(line(PAD, y, W - PAD, y).stroke("#cbd5e1").width("1").done());
    let table_row_h = 22.0;
    let mut stripe_idx = 0usize;

    let push_table_row = |body: &mut Vec<String>,
                          y: &mut f64,
                          stripe_idx: &mut usize,
                          row: &Row,
                          bold: bool,
                          stripe: bool| {
        let base = *y + 15.5;
        if stripe {
            body.push(
                rect(PAD, *y + 1.0, CONTENT_W, table_row_h - 2.0)
                    .fill(PANEL)
                    .rx("3")
                    .done(),
            );
        }
        let weight = if bold { "700" } else { "400" };
        body.push(
            text(col_group, base, &truncate(&row.label, 30))
                .size("11.5")
                .weight(weight)
                .done(),
        );
        let a = row.model_a;
        let b = row.model_b;
        let values = [
            row.n.to_string(),
            fmt_num(f_opt(field(a, "mean")), 4, false),
            fmt_pct(f_opt(field(a, "acceptable_rate")), 1),
            fmt_pct(f_opt(field(a, "medium_rate")), 1),
            fmt_pct(f_opt(field(a, "high_rate")), 1),
            fmt_num(f_opt(field(b, "mean")), 4, false),
            fmt_pct(f_opt(field(b, "acceptable_rate")), 1),
            fmt_pct(f_opt(field(b, "medium_rate")), 1),
            fmt_pct(f_opt(field(b, "high_rate")), 1),
        ];
        for ((name, cx), value) in cols.iter().zip(values.iter()) {
            body.push(
                text(*cx, base, value)
                    .size("11")
                    .fill(if name.ends_with("mean") || *name == "n" {
                        INK
                    } else {
                        MUTED
                    })
                    .anchor("end")
                    .family(FONT_MONO)
                    .weight(weight)
                    .done(),
            );
        }
        *y += table_row_h;
        *stripe_idx += 1;
    };

    push_table_row(&mut body, &mut y, &mut stripe_idx, &rows[0], true, false);
    for row in rows.iter().skip(1) {
        if row.kind == RowKind::Section {
            y += 6.0;
            body.push(
                text(col_group, y + 14.0, &row.label.to_uppercase())
                    .size("10")
                    .weight("700")
                    .fill(MUTED)
                    .extra("letter-spacing=\"0.06em\"")
                    .done(),
            );
            y += 20.0;
            stripe_idx = 0;
        } else {
            let stripe = stripe_idx % 2 == 1;
            push_table_row(&mut body, &mut y, &mut stripe_idx, row, false, stripe);
        }
    }

    // ---------------------------------------------------------------- footer
    y += 16.0;
    body.push(line(PAD, y, W - PAD, y).stroke(LINE).width("1").done());
    y += 17.0;
    let version = match result.get("version") {
        Some(JsonValue::Str(s)) => s.as_str(),
        _ => "",
    };
    let footer = format!(
        "Generated by cofold-eval v{} · github.com/partrita/cofold-eval · Δ = A − B · DockQ thresholds: Acceptable ≥ 0.23 · Medium ≥ 0.49 · High ≥ 0.80",
        version
    );
    body.push(text(PAD, y, &footer).size("10").fill(FAINT).done());
    let height = py_round_int(y + 26.0);

    let defs = "<defs><linearGradient id=\"bg\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0%\" stop-color=\"#ffffff\"/><stop offset=\"100%\" stop-color=\"#fbfdff\"/></linearGradient></defs>";
    let header = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"cofold-eval benchmark report\">",
        W as i64, height, W as i64, height
    );
    let background = rect(0.0, 0.0, W, height as f64).fill("url(#bg)").done();
    let mut parts: Vec<String> = vec![header, defs.to_string(), background];
    parts.extend(body);
    parts.push("</svg>".to_string());
    format!("{}\n", parts.join("\n"))
}

// Keep f1 referenced (coordinate formatting helper used by tests).
#[allow(dead_code)]
pub fn coord(value: f64) -> String {
    f1(value)
}
