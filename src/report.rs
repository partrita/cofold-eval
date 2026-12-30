//! Human-readable renderers (Markdown tables, verdicts) for cofold-eval results.

use crate::json::JsonValue;
use crate::pyutil::{py_is_space, py_str_float};
use crate::vals::{b_req, f_opt, f_req, field, i_req, s_req};

pub const MINUS: &str = "\u{2212}";

/// Format a float (or None) with fixed decimals (Python `f"{value:.{digits}f}"`).
pub fn fmt_num(value: Option<f64>, digits: usize, unicode_minus: bool) -> String {
    let Some(value) = value else {
        return "n/a".to_string();
    };
    let mut text = format!("{:.*}", digits, value);
    if let Some(stripped) = text.strip_prefix('-') {
        let as_float: f64 = text.parse().unwrap_or(0.0);
        if as_float == 0.0 {
            text = stripped.to_string();
        } else if unicode_minus {
            text = format!("{}{}", MINUS, stripped);
        }
    }
    text
}

/// Python `f"{value:,.0f}"`-style integer with thousands separators.
pub fn fmt_int_commas(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if negative {
        format!("-{}", out)
    } else {
        out
    }
}

/// Format a p-value compactly.
pub fn fmt_p(p: Option<f64>) -> String {
    let Some(p) = p else {
        return "n/a".to_string();
    };
    if p < 1e-4 {
        return "<0.0001".to_string();
    }
    if p > 0.999 {
        return ">0.999".to_string();
    }
    if p >= 0.001 {
        return format!("{:.4}", p);
    }
    format!("{:.5}", p)
}

/// Format a p-value for use after ``p`` / ``bootstrap p``.
pub fn fmt_p_eq(p: Option<f64>) -> String {
    let Some(p) = p else {
        return "= n/a".to_string();
    };
    if p < 1e-4 {
        return "< 0.0001".to_string();
    }
    if p > 0.999 {
        return "> 0.999".to_string();
    }
    if p >= 0.001 {
        return format!("= {:.4}", p);
    }
    format!("= {:.5}", p)
}

pub fn fmt_pct(rate: Option<f64>, digits: usize) -> String {
    let Some(rate) = rate else {
        return "n/a".to_string();
    };
    format!("{:.*}%", digits, rate * 100.0)
}

pub fn fmt_ci(lo: Option<f64>, hi: Option<f64>, digits: usize) -> String {
    if lo.is_none() || hi.is_none() {
        return "n/a".to_string();
    }
    format!(
        "[{}, {}]",
        fmt_num(lo, digits, false),
        fmt_num(hi, digits, false)
    )
}

fn sample_ids(ids: &[String], limit: usize) -> String {
    if ids.is_empty() {
        return "-".to_string();
    }
    let shown_count = ids.len().min(limit);
    let mut shown = ids[..shown_count].join(", ");
    if ids.len() > limit {
        shown.push_str(&format!(", … (+{} more)", ids.len() - limit));
    }
    shown
}

/// One-sentence statistical verdict for the overall paired comparison.
pub fn verdict(result: &JsonValue) -> String {
    let summary = field(result, "summary");
    let diff = field(summary, "difference");
    let label_a = s_req(field(field(field(result, "models"), "a"), "label"));
    let label_b = s_req(field(field(field(result, "models"), "b"), "label"));
    let alpha = f_req(field(field(result, "parameters"), "alpha"));
    let n = i_req(field(diff, "n"));
    let p_value = f_opt(field(diff, "p_value"));
    if n < 2 || p_value.is_none() {
        return "Not enough paired targets for a statistical test (n < 2).".to_string();
    }
    let p_text = fmt_p_eq(p_value);
    let mean = f_opt(field(diff, "mean"));
    let delta = fmt_num(mean, 4, false);
    let ci = fmt_ci(
        f_opt(field(diff, "ci_low")),
        f_opt(field(diff, "ci_high")),
        4,
    );
    let alpha_text = py_str_float(alpha);
    if b_req(field(diff, "significant")) {
        let mean_value = mean.unwrap_or(0.0);
        let winner = if mean_value < 0.0 {
            format!("**{}** is significantly better than {}", label_b, label_a)
        } else if mean_value > 0.0 {
            format!("**{}** is significantly better than {}", label_a, label_b)
        } else {
            "Difference is significant".to_string()
        };
        return format!(
            "{} on paired targets: Δ = {} (95% CI {}, bootstrap p {}; α = {}). Δ is defined as {} − {}.",
            winner, delta, ci, p_text, alpha_text, label_a, label_b
        );
    }
    format!(
        "No statistically significant difference between {} and {} at α = {}: Δ = {} (95% CI {}, bootstrap p {}). Δ is defined as {} − {}.",
        label_a, label_b, alpha_text, delta, ci, p_text, label_a, label_b
    )
}

fn summary_table_rows(result: &JsonValue) -> Vec<String> {
    let summary = field(result, "summary");
    let label_a = s_req(field(field(field(result, "models"), "a"), "label"));
    let label_b = s_req(field(field(field(result, "models"), "b"), "label"));
    let mut lines = vec![
        "| Model | n | Mean DockQ | Median | SD | Min | Max | ≥0.23 Acceptable | ≥0.49 Medium | ≥0.80 High |".to_string(),
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|".to_string(),
    ];
    for (label, key) in [(label_a, "model_a"), (label_b, "model_b")] {
        let stats = field(summary, key);
        let cells = [
            label.to_string(),
            i_req(field(stats, "n")).to_string(),
            fmt_num(f_opt(field(stats, "mean")), 4, false),
            fmt_num(f_opt(field(stats, "median")), 4, false),
            fmt_num(f_opt(field(stats, "std")), 4, false),
            fmt_num(f_opt(field(stats, "min")), 3, false),
            fmt_num(f_opt(field(stats, "max")), 3, false),
            fmt_pct(f_opt(field(stats, "acceptable_rate")), 1),
            fmt_pct(f_opt(field(stats, "medium_rate")), 1),
            fmt_pct(f_opt(field(stats, "high_rate")), 1),
        ];
        lines.push(format!("| {} |", cells.join(" | ")));
    }
    lines
}

fn breakdown_table(result: &JsonValue, breakdown: &JsonValue) -> Vec<String> {
    let label_a = s_req(field(field(field(result, "models"), "a"), "label"));
    let label_b = s_req(field(field(field(result, "models"), "b"), "label"));
    let mut lines = vec![
        format!(
            "| Group | n | {} mean | {} mean | Δ (A − B) | 95% CI | p | A ≥0.23 | B ≥0.23 | A ≥0.49 | B ≥0.49 | A ≥0.80 | B ≥0.80 |",
            label_a, label_b
        ),
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|".to_string(),
    ];
    for group in field(breakdown, "groups").as_array().unwrap() {
        let diff = field(group, "difference");
        let sa = field(group, "model_a");
        let sb = field(group, "model_b");
        let cells = [
            s_req(field(group, "label")).to_string(),
            i_req(field(group, "n")).to_string(),
            fmt_num(f_opt(field(sa, "mean")), 4, false),
            fmt_num(f_opt(field(sb, "mean")), 4, false),
            fmt_num(f_opt(field(diff, "mean")), 4, false),
            fmt_ci(
                f_opt(field(diff, "ci_low")),
                f_opt(field(diff, "ci_high")),
                4,
            ),
            fmt_p(f_opt(field(diff, "p_value"))),
            fmt_pct(f_opt(field(sa, "acceptable_rate")), 1),
            fmt_pct(f_opt(field(sb, "acceptable_rate")), 1),
            fmt_pct(f_opt(field(sa, "medium_rate")), 1),
            fmt_pct(f_opt(field(sb, "medium_rate")), 1),
            fmt_pct(f_opt(field(sa, "high_rate")), 1),
            fmt_pct(f_opt(field(sb, "high_rate")), 1),
        ];
        lines.push(format!("| {} |", cells.join(" | ")));
    }
    lines
}

/// Render the full comparison as a Markdown report (terminal- and PR-friendly).
pub fn render_markdown(result: &JsonValue, svg_path: Option<&str>) -> String {
    let models = field(result, "models");
    let label_a = s_req(field(field(models, "a"), "label"));
    let label_b = s_req(field(field(models, "b"), "label"));
    let targets = field(result, "targets");
    let params = field(result, "parameters");
    let diff = field(field(result, "summary"), "difference");
    let mut lines: Vec<String> = Vec::new();
    lines.push("## cofold-eval — paired benchmark report".to_string());
    lines.push(String::new());
    lines.push(format!(
        "**{}** (`{}`) vs **{}** (`{}`)",
        label_a,
        s_req(field(field(models, "a"), "path")),
        label_b,
        s_req(field(field(models, "b"), "path"))
    ));
    lines.push(String::new());
    lines.push("| Target set | Value |".to_string());
    lines.push("|---|---|".to_string());
    lines.push(format!(
        "| Paired targets | {} |",
        i_req(field(targets, "paired"))
    ));
    lines.push(format!(
        "| Rows | A: {} · B: {} |",
        i_req(field(targets, "rows_a")),
        i_req(field(targets, "rows_b"))
    ));
    let ids_of = |block: &str| -> Vec<String> {
        field(targets, block)
            .get("ids")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|v| match v {
                        JsonValue::Str(s) => s.clone(),
                        other => crate::data::to_cell(other),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    lines.push(format!(
        "| Only in A ({}) | {} |",
        i_req(field(field(targets, "only_in_a"), "count")),
        sample_ids(&ids_of("only_in_a"), 10)
    ));
    lines.push(format!(
        "| Only in B ({}) | {} |",
        i_req(field(field(targets, "only_in_b"), "count")),
        sample_ids(&ids_of("only_in_b"), 10)
    ));
    lines.push(format!(
        "| Duplicate IDs | A: {} · B: {} |",
        i_req(field(field(targets, "duplicates_a"), "count")),
        i_req(field(field(targets, "duplicates_b"), "count"))
    ));
    lines.push(format!(
        "| Invalid scores | A: {} · B: {} |",
        i_req(field(field(targets, "invalid_scores_a"), "count")),
        i_req(field(field(targets, "invalid_scores_b"), "count"))
    ));
    lines.push(format!(
        "| Excluded (matched, invalid score) | {} |",
        i_req(field(field(targets, "excluded_matched_invalid"), "count"))
    ));
    lines.push(format!(
        "| Bootstrap | {} resamples · seed {} · α = {} |",
        fmt_int_commas(i_req(field(params, "n_boot"))),
        i_req(field(params, "seed")),
        py_str_float(f_req(field(params, "alpha")))
    ));
    lines.push(String::new());
    lines.push(format!(
        "### Model summary (paired targets, n = {})",
        i_req(field(targets, "paired"))
    ));
    lines.push(String::new());
    lines.extend(summary_table_rows(result));
    lines.push(String::new());
    lines.push(format!(
        "### Paired difference (Δ = {} − {})",
        label_a, label_b
    ));
    lines.push(String::new());
    lines.push("| Metric | Value |".to_string());
    lines.push("|---|---:|".to_string());
    lines.push(format!(
        "| Mean Δ (A − B) | {} |",
        fmt_num(f_opt(field(diff, "mean")), 4, false)
    ));
    lines.push(format!(
        "| Median Δ | {} |",
        fmt_num(f_opt(field(diff, "median")), 4, false)
    ));
    lines.push(format!(
        "| 95% bootstrap CI | {} |",
        fmt_ci(
            f_opt(field(diff, "ci_low")),
            f_opt(field(diff, "ci_high")),
            4
        )
    ));
    lines.push(format!(
        "| Bootstrap p-value (two-sided) | {} |",
        fmt_p(f_opt(field(diff, "p_value")))
    ));
    lines.push(format!(
        "| Bootstrap SE | {} |",
        fmt_num(f_opt(field(diff, "boot_se")), 4, false)
    ));
    lines.push(format!(
        "| Prob. A > B (bootstrap) | {} |",
        fmt_num(f_opt(field(diff, "prob_a_better")), 4, false)
    ));
    match f_opt(field(diff, "t_stat")) {
        Some(t_stat) => {
            let mut t_text = fmt_num(Some(t_stat), 3, false);
            if t_stat == f64::INFINITY {
                t_text = "+inf".to_string();
            } else if t_stat == f64::NEG_INFINITY {
                t_text = "-inf".to_string();
            }
            lines.push(format!(
                "| Paired t | {} (df = {}, p {}) |",
                t_text,
                i_req(field(diff, "t_df")),
                fmt_p_eq(f_opt(field(diff, "t_p_value")))
            ));
        }
        None => lines.push("| Paired t | n/a |".to_string()),
    }
    lines.push(format!(
        "| Spearman ρ (A vs B) | {} (p {}) |",
        fmt_num(f_opt(field(diff, "spearman_rho")), 3, false),
        fmt_p_eq(f_opt(field(diff, "spearman_p")))
    ));
    lines.push(String::new());
    lines.push(format!("**Verdict:** {}", verdict(result)));
    lines.push(String::new());

    let breakdowns = field(result, "breakdowns").as_array().unwrap();
    for breakdown in breakdowns {
        let kind = s_req(field(breakdown, "kind"));
        if kind == "group" {
            lines.push(format!(
                "### Breakdown by `{}`",
                s_req(field(breakdown, "column"))
            ));
            lines.push(String::new());
        } else {
            lines.push(format!(
                "### Breakdown by CDR-H3 length (`{}`)",
                s_req(field(breakdown, "column"))
            ));
            lines.push(String::new());
            let groups = field(breakdown, "groups").as_array().unwrap();
            let bin_labels: Vec<String> = groups
                .iter()
                .map(|g| s_req(field(g, "label")).to_string())
                .collect();
            let edges: Vec<String> = field(breakdown, "edges")
                .as_array()
                .unwrap()
                .iter()
                .map(|e| crate::pyutil::py_format_g(f_req(e)))
                .collect();
            lines.push(format!(
                "_Bins: {} (inclusive integer upper bounds: {})._",
                bin_labels.join(" · "),
                edges.join(", ")
            ));
            lines.push(String::new());
        }
        lines.extend(breakdown_table(result, breakdown));
        if kind == "bins"
            && (i_req(field(breakdown, "skipped_empty")) != 0
                || i_req(field(breakdown, "skipped_non_numeric")) != 0)
        {
            lines.push(String::new());
            lines.push(format!(
                "_{} target(s) without a value and {} non-numeric value(s) were left out of this breakdown._",
                i_req(field(breakdown, "skipped_empty")),
                i_req(field(breakdown, "skipped_non_numeric"))
            ));
        }
        lines.push(String::new());
        let groups = field(breakdown, "groups").as_array().unwrap();
        if !groups.is_empty() && groups.iter().all(|g| i_req(field(g, "n")) < 2) {
            lines.push(
                "_Some groups have fewer than 2 targets; those rows show point estimates only._"
                    .to_string(),
            );
            lines.push(String::new());
        }
    }

    if let Some(JsonValue::Array(warnings)) = result.get("warnings") {
        if !warnings.is_empty() {
            lines.push("### Warnings".to_string());
            lines.push(String::new());
            for warning in warnings {
                lines.push(format!("- {}", s_req(warning)));
            }
            lines.push(String::new());
        }
    }

    if let Some(path) = svg_path {
        lines.push(format!("![cofold-eval report]({})", path));
        lines.push(String::new());
    }

    let joined = lines.join("\n");
    format!("{}\n", joined.trim_end_matches(py_is_space))
}
