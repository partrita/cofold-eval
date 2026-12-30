//! Paired benchmark comparison: inner join, summaries, bootstrap, stratified breakdowns.

use std::collections::HashMap;

use crate::data::{load_table, resolve_column, DataError, Table, ID_CANDIDATES, SCORE_CANDIDATES};
use crate::json::JsonValue;
use crate::pyutil::{casefold, py_float_parse, py_format_g, py_strip};
use crate::stats::{mean, median, paired_bootstrap, paired_t_test, spearman, stdev};
use crate::vals::{obj, set_field};
use crate::{TOOL_NAME, VERSION};

/// Standard DockQ quality thresholds (Basu & Wallner, PLoS ONE 2016).
pub const ACCEPTABLE_THRESHOLD: f64 = 0.23;
pub const MEDIUM_THRESHOLD: f64 = 0.49;
pub const HIGH_THRESHOLD: f64 = 0.80;

pub const DEFAULT_CDR_BINS: [f64; 2] = [11.0, 16.0];

#[derive(Debug, Clone)]
pub struct CompareOptions {
    pub id_col: Option<String>,
    pub score_col: Option<String>,
    pub label_a: Option<String>,
    pub label_b: Option<String>,
    pub group_cols: Vec<String>,
    pub cdr_col: Option<String>,
    pub cdr_bins: Vec<f64>,
    pub n_boot: i64,
    pub seed: i64,
    pub alpha: f64,
}

impl Default for CompareOptions {
    fn default() -> Self {
        CompareOptions {
            id_col: None,
            score_col: None,
            label_a: None,
            label_b: None,
            group_cols: Vec::new(),
            cdr_col: None,
            cdr_bins: DEFAULT_CDR_BINS.to_vec(),
            n_boot: 20_000,
            seed: 42,
            alpha: 0.05,
        }
    }
}

/// One model's benchmark table indexed by target ID.
pub struct Benchmark<'a> {
    pub table: &'a Table,
    pub id_col: String,
    pub score_col: String,
    id_index: Option<usize>,
    score_index: Option<usize>,
    pub scores: HashMap<String, f64>,
    /// target id → row index in `table.rows`
    row_by_id: HashMap<String, usize>,
    pub invalid_rows: Vec<JsonValue>,
    pub duplicate_ids: Vec<String>,
    pub id_order: Vec<String>,
}

impl<'a> Benchmark<'a> {
    pub fn row_value(&self, target_id: &str, col_index: Option<usize>) -> String {
        match (self.row_by_id.get(target_id), col_index) {
            (Some(&row_idx), Some(col_idx)) => self.table.row_value(row_idx, Some(col_idx)),
            _ => String::new(),
        }
    }

    pub fn row_count(&self) -> usize {
        self.table.rows.len()
    }
}

fn parse_score(raw: &str) -> (Option<f64>, Option<&'static str>) {
    let text = py_strip(raw);
    if text.is_empty() {
        return (None, Some("empty"));
    }
    let Some(value) = py_float_parse(text) else {
        return (None, Some("not-a-number"));
    };
    if value.is_nan() {
        return (None, Some("nan"));
    }
    if value.is_infinite() {
        return (None, Some("inf"));
    }
    (Some(value), None)
}

pub fn build_benchmark<'a>(
    table: &'a Table,
    id_col: &str,
    score_col: &str,
) -> Result<Benchmark<'a>, DataError> {
    let id_index = table.col_index(id_col);
    let score_index = table.col_index(score_col);
    let mut bench = Benchmark {
        table,
        id_col: id_col.to_string(),
        score_col: score_col.to_string(),
        id_index,
        score_index,
        scores: HashMap::new(),
        row_by_id: HashMap::new(),
        invalid_rows: Vec::new(),
        duplicate_ids: Vec::new(),
        id_order: Vec::new(),
    };
    for row_idx in 0..table.rows.len() {
        let index = row_idx + 1;
        let target_id = py_strip(&table.row_value(row_idx, bench.id_index)).to_string();
        let raw_score = table.row_value(row_idx, bench.score_index);
        if target_id.is_empty() {
            bench.invalid_rows.push(obj(vec![
                ("row", JsonValue::Int(index as i64)),
                ("id", JsonValue::Str(String::new())),
                ("value", JsonValue::Str(raw_score)),
                ("reason", JsonValue::Str("missing-id".to_string())),
            ]));
            continue;
        }
        if bench.row_by_id.contains_key(&target_id) {
            if !bench.duplicate_ids.contains(&target_id) {
                bench.duplicate_ids.push(target_id);
            }
            continue;
        }
        bench.id_order.push(target_id.clone());
        bench.row_by_id.insert(target_id.clone(), row_idx);
        let (value, reason) = parse_score(&raw_score);
        let Some(value) = value else {
            bench.invalid_rows.push(obj(vec![
                ("row", JsonValue::Int(index as i64)),
                ("id", JsonValue::Str(target_id)),
                ("value", JsonValue::Str(raw_score)),
                ("reason", JsonValue::Str(reason.unwrap_or("").to_string())),
            ]));
            continue;
        };
        bench.scores.insert(target_id, value);
    }
    Ok(bench)
}

fn column_lookup(table: &Table, name: &str) -> Option<String> {
    if table.columns.iter().any(|c| c == name) {
        return Some(name.to_string());
    }
    let key = casefold(name);
    for col in &table.columns {
        if casefold(col) == key {
            return Some(col.clone());
        }
    }
    None
}

pub fn model_summary(values: &[f64]) -> JsonValue {
    let n = values.len();
    if n == 0 {
        return obj(vec![
            ("n", JsonValue::Int(0)),
            ("mean", JsonValue::Null),
            ("median", JsonValue::Null),
            ("std", JsonValue::Null),
            ("min", JsonValue::Null),
            ("max", JsonValue::Null),
            ("acceptable_rate", JsonValue::Null),
            ("medium_rate", JsonValue::Null),
            ("high_rate", JsonValue::Null),
        ]);
    }
    let n_f = n as f64;
    let acceptable = values
        .iter()
        .filter(|v| **v >= ACCEPTABLE_THRESHOLD)
        .count() as f64
        / n_f;
    let medium = values.iter().filter(|v| **v >= MEDIUM_THRESHOLD).count() as f64 / n_f;
    let high = values.iter().filter(|v| **v >= HIGH_THRESHOLD).count() as f64 / n_f;
    let min = values.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    obj(vec![
        ("n", JsonValue::Int(n as i64)),
        ("mean", JsonValue::Float(mean(values).unwrap_or(f64::NAN))),
        (
            "median",
            JsonValue::Float(median(values).unwrap_or(f64::NAN)),
        ),
        ("std", JsonValue::Float(stdev(values))),
        ("min", JsonValue::Float(min)),
        ("max", JsonValue::Float(max)),
        ("acceptable_rate", JsonValue::Float(acceptable)),
        ("medium_rate", JsonValue::Float(medium)),
        ("high_rate", JsonValue::Float(high)),
    ])
}

fn difference_summary(
    a_values: &[f64],
    b_values: &[f64],
    n_boot: i64,
    seed: i64,
    alpha: f64,
) -> JsonValue {
    let diffs: Vec<f64> = a_values
        .iter()
        .zip(b_values.iter())
        .map(|(a, b)| a - b)
        .collect();
    let n = diffs.len();
    if n < 2 {
        let mean_value = if diffs.is_empty() {
            JsonValue::Null
        } else {
            JsonValue::Float(mean(&diffs).unwrap_or(f64::NAN))
        };
        let median_value = if diffs.is_empty() {
            JsonValue::Null
        } else {
            JsonValue::Float(median(&diffs).unwrap_or(f64::NAN))
        };
        return obj(vec![
            ("n", JsonValue::Int(n as i64)),
            (
                "definition",
                JsonValue::Str("model_a - model_b".to_string()),
            ),
            ("mean", mean_value),
            ("median", median_value),
            ("ci_low", JsonValue::Null),
            ("ci_high", JsonValue::Null),
            ("p_value", JsonValue::Null),
            ("significant", JsonValue::Null),
            ("boot_se", JsonValue::Null),
            ("prob_a_better", JsonValue::Null),
            ("t_stat", JsonValue::Null),
            ("t_df", JsonValue::Null),
            ("t_p_value", JsonValue::Null),
            ("spearman_rho", JsonValue::Null),
            ("spearman_p", JsonValue::Null),
        ]);
    }
    // Python `paired_bootstrap(diffs, n_boot=n_boot, ...)` — n_boot was validated >= 1.
    let boot =
        paired_bootstrap(&diffs, n_boot as usize, seed, alpha).expect("validated bootstrap args");
    let t_res = paired_t_test(&diffs);
    let (rho, rho_p) = spearman(a_values, b_values).expect("equal-length sequences");
    let opt_float = |value: Option<f64>| match value {
        Some(v) => JsonValue::Float(v),
        None => JsonValue::Null,
    };
    obj(vec![
        ("n", JsonValue::Int(n as i64)),
        (
            "definition",
            JsonValue::Str("model_a - model_b".to_string()),
        ),
        ("mean", JsonValue::Float(boot.mean_diff)),
        (
            "median",
            JsonValue::Float(median(&diffs).unwrap_or(f64::NAN)),
        ),
        ("ci_low", JsonValue::Float(boot.ci_low)),
        ("ci_high", JsonValue::Float(boot.ci_high)),
        ("p_value", JsonValue::Float(boot.p_value)),
        ("significant", JsonValue::Bool(boot.significant)),
        ("boot_se", JsonValue::Float(boot.boot_se)),
        ("prob_a_better", JsonValue::Float(boot.prob_a_better)),
        ("t_stat", opt_float(t_res.t_stat)),
        (
            "t_df",
            match t_res.df {
                Some(df) => JsonValue::Int(df),
                None => JsonValue::Null,
            },
        ),
        ("t_p_value", opt_float(t_res.t_p_value)),
        (
            "spearman_rho",
            if rho.is_nan() {
                JsonValue::Null
            } else {
                JsonValue::Float(rho)
            },
        ),
        (
            "spearman_p",
            if rho_p.is_nan() {
                JsonValue::Null
            } else {
                JsonValue::Float(rho_p)
            },
        ),
        ("n_boot", JsonValue::Int(n_boot)),
        ("seed", JsonValue::Int(seed)),
        ("alpha", JsonValue::Float(alpha)),
    ])
}

pub fn subset_comparison(
    a_values: &[f64],
    b_values: &[f64],
    n_boot: i64,
    seed: i64,
    alpha: f64,
) -> JsonValue {
    obj(vec![
        ("n", JsonValue::Int(a_values.len() as i64)),
        ("model_a", model_summary(a_values)),
        ("model_b", model_summary(b_values)),
        (
            "difference",
            difference_summary(a_values, b_values, n_boot, seed, alpha),
        ),
    ])
}

fn fmt_edge(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9e18 {
        return format!("{}", value as i64);
    }
    py_format_g(value)
}

/// Labels for inclusive integer upper-bound edges, e.g. (11, 16) -> ≤11, 12–16, ≥17.
pub fn cdr_bin_labels(edges: &[f64]) -> Result<Vec<String>, DataError> {
    let mut cuts: Vec<f64> = edges.to_vec();
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if cuts.is_empty() {
        return Err(DataError("cdr bins need at least one edge".to_string()));
    }
    let mut labels = vec![format!("≤{}", fmt_edge(cuts[0]))];
    for pair in cuts.windows(2) {
        labels.push(format!("{}–{}", fmt_edge(pair[0] + 1.0), fmt_edge(pair[1])));
    }
    labels.push(format!("≥{}", fmt_edge(cuts[cuts.len() - 1] + 1.0)));
    Ok(labels)
}

/// Assign each non-missing CDR length to a bin index. Returns (indices per bin, skipped).
pub fn assign_cdr_bins(values: &[Option<f64>], edges: &[f64]) -> (Vec<Vec<usize>>, usize) {
    let mut cuts: Vec<f64> = edges.to_vec();
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut bins: Vec<Vec<usize>> = vec![Vec::new(); cuts.len() + 1];
    let mut skipped = 0usize;
    for (idx, value) in values.iter().enumerate() {
        let Some(value) = value else {
            skipped += 1;
            continue;
        };
        let mut placed = false;
        for (bin_idx, edge) in cuts.iter().enumerate() {
            if *value <= *edge {
                bins[bin_idx].push(idx);
                placed = true;
                break;
            }
        }
        if !placed {
            bins[cuts.len()].push(idx);
        }
    }
    (bins, skipped)
}

fn sort_group_labels(labels: &[String]) -> Vec<String> {
    let mut numeric: Vec<(String, f64)> = Vec::new();
    let mut all_numeric = true;
    for label in labels {
        match py_float_parse(label) {
            Some(v) => numeric.push((label.clone(), v)),
            None => {
                all_numeric = false;
                break;
            }
        }
    }
    if all_numeric {
        let mut pairs: Vec<(usize, (String, f64))> = numeric.into_iter().enumerate().collect();
        pairs.sort_by(|a, b| {
            a.1 .1
                .partial_cmp(&b.1 .1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        return pairs.into_iter().map(|(_, (label, _))| label).collect();
    }
    let mut sorted: Vec<(usize, String)> = labels
        .iter()
        .map(|l| (0usize, l.clone()))
        .enumerate()
        .map(|(idx, (_, l))| (idx, l))
        .collect();
    sorted.sort_by(|a, b| {
        casefold(&a.1)
            .cmp(&casefold(&b.1))
            .then_with(|| a.0.cmp(&b.0))
    });
    sorted.into_iter().map(|(_, l)| l).collect()
}

/// Load two benchmark files and compare them.
pub fn compare_files(
    path_a: &str,
    path_b: &str,
    opts: &CompareOptions,
) -> Result<JsonValue, DataError> {
    let table_a = load_table(path_a)?;
    let table_b = load_table(path_b)?;
    compare_tables(&table_a, &table_b, opts)
}

/// Compare model A against model B on the paired (inner-joined) target set.
pub fn compare_tables(
    table_a: &Table,
    table_b: &Table,
    opts: &CompareOptions,
) -> Result<JsonValue, DataError> {
    if opts.n_boot < 1 {
        return Err(DataError("--n-boot must be >= 1".to_string()));
    }
    if !(opts.alpha > 0.0 && opts.alpha < 1.0) {
        return Err(DataError("--alpha must be between 0 and 1".to_string()));
    }
    let cuts: Vec<f64> = if opts.cdr_col.is_some() {
        let mut cuts = opts.cdr_bins.clone();
        cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        cuts
    } else {
        Vec::new()
    };
    if opts.cdr_col.is_some() && cuts.is_empty() {
        return Err(DataError(
            "--cdr-bins needs at least one edge value".to_string(),
        ));
    }

    let id_col_a = resolve_column(
        table_a,
        opts.id_col.as_deref(),
        "target ID",
        &ID_CANDIDATES,
        "id-col",
    )?;
    let id_col_b = resolve_column(
        table_b,
        opts.id_col.as_deref(),
        "target ID",
        &ID_CANDIDATES,
        "id-col",
    )?;
    let score_col_a = resolve_column(
        table_a,
        opts.score_col.as_deref(),
        "score",
        &SCORE_CANDIDATES,
        "score-col",
    )?;
    let score_col_b = resolve_column(
        table_b,
        opts.score_col.as_deref(),
        "score",
        &SCORE_CANDIDATES,
        "score-col",
    )?;

    let bench_a = build_benchmark(table_a, &id_col_a, &score_col_a)?;
    let bench_b = build_benchmark(table_b, &id_col_b, &score_col_b)?;

    let label_a = match &opts.label_a {
        Some(l) if !l.is_empty() => l.clone(),
        _ => table_a.stem(),
    };
    let label_b = match &opts.label_b {
        Some(l) if !l.is_empty() => l.clone(),
        _ => table_b.stem(),
    };

    let mut paired_ids: Vec<String> = Vec::new();
    let mut only_in_a: Vec<String> = Vec::new();
    let mut excluded_invalid: Vec<String> = Vec::new();
    for target_id in &bench_a.id_order {
        if !bench_b.row_by_id.contains_key(target_id) {
            only_in_a.push(target_id.clone());
            continue;
        }
        if bench_a.scores.contains_key(target_id) && bench_b.scores.contains_key(target_id) {
            paired_ids.push(target_id.clone());
        } else {
            excluded_invalid.push(target_id.clone());
        }
    }
    let only_in_b: Vec<String> = bench_b
        .id_order
        .iter()
        .filter(|tid| !bench_a.row_by_id.contains_key(*tid))
        .cloned()
        .collect();

    if paired_ids.len() < 2 {
        return Err(DataError(format!(
            "need at least 2 paired targets with valid scores, found {} (only in A: {}, only in B: {}, excluded invalid: {})",
            paired_ids.len(),
            only_in_a.len(),
            only_in_b.len(),
            excluded_invalid.len()
        )));
    }

    let a_values: Vec<f64> = paired_ids.iter().map(|tid| bench_a.scores[tid]).collect();
    let b_values: Vec<f64> = paired_ids.iter().map(|tid| bench_b.scores[tid]).collect();

    let mut summary = subset_comparison(&a_values, &b_values, opts.n_boot, opts.seed, opts.alpha);
    set_field(&mut summary, "label_a", JsonValue::Str(label_a.clone()));
    set_field(&mut summary, "label_b", JsonValue::Str(label_b.clone()));

    let mut breakdowns: Vec<JsonValue> = Vec::new();

    let meta_values = |requested: &str| -> Result<(Vec<String>, String), DataError> {
        let col_a = column_lookup(table_a, requested);
        let col_b = column_lookup(table_b, requested);
        if col_a.is_none() && col_b.is_none() {
            return Err(DataError(format!(
                "column '{}' not found in either table. A columns: {}; B columns: {}",
                requested,
                table_a.columns.join(", "),
                table_b.columns.join(", ")
            )));
        }
        let resolved = col_a.clone().or_else(|| col_b.clone()).unwrap();
        let idx_a = col_a.as_ref().and_then(|name| table_a.col_index(name));
        let idx_b = col_b.as_ref().and_then(|name| table_b.col_index(name));
        let mut values: Vec<String> = Vec::with_capacity(paired_ids.len());
        for tid in &paired_ids {
            let va = bench_a.row_value(tid, idx_a);
            let vb = bench_b.row_value(tid, idx_b);
            let va_stripped = py_strip(&va);
            let value = if !va.is_empty() && !va_stripped.is_empty() {
                va_stripped.to_string()
            } else {
                py_strip(&vb).to_string()
            };
            values.push(value);
        }
        Ok((values, resolved))
    };

    for (b_idx, requested) in opts.group_cols.iter().enumerate() {
        let (values, resolved) = meta_values(requested)?;
        // Ordered grouping like Python dict insertion order.
        let mut grouped: Vec<(String, Vec<usize>)> = Vec::new();
        for (idx, value) in values.iter().enumerate() {
            let label = if value.is_empty() {
                "(empty)".to_string()
            } else {
                value.clone()
            };
            if let Some(slot) = grouped.iter_mut().find(|(l, _)| *l == label) {
                slot.1.push(idx);
            } else {
                grouped.push((label, vec![idx]));
            }
        }
        let labels: Vec<String> = grouped.iter().map(|(l, _)| l.clone()).collect();
        let mut groups: Vec<JsonValue> = Vec::new();
        for (g_idx, label) in sort_group_labels(&labels).into_iter().enumerate() {
            let indices = &grouped.iter().find(|(l, _)| *l == label).unwrap().1;
            let a_sub: Vec<f64> = indices.iter().map(|&i| a_values[i]).collect();
            let b_sub: Vec<f64> = indices.iter().map(|&i| b_values[i]).collect();
            let group_seed = opts.seed + 7919 * (b_idx as i64 + 1) + g_idx as i64;
            let mut comp = subset_comparison(&a_sub, &b_sub, opts.n_boot, group_seed, opts.alpha);
            set_field(&mut comp, "label", JsonValue::Str(label));
            groups.push(comp);
        }
        breakdowns.push(obj(vec![
            ("column", JsonValue::Str(resolved)),
            ("kind", JsonValue::Str("group".to_string())),
            ("groups", JsonValue::Array(groups)),
        ]));
    }

    if let Some(cdr_col) = &opts.cdr_col {
        let (raw_values, resolved) = meta_values(cdr_col)?;
        let mut numeric_values: Vec<Option<f64>> = Vec::with_capacity(raw_values.len());
        let mut non_numeric = 0usize;
        for value in &raw_values {
            if value.is_empty() {
                numeric_values.push(None);
                continue;
            }
            match py_float_parse(value) {
                Some(v) => numeric_values.push(Some(v)),
                None => {
                    numeric_values.push(None);
                    non_numeric += 1;
                }
            }
        }
        let (bins, skipped_empty) = assign_cdr_bins(&numeric_values, &cuts);
        let labels = cdr_bin_labels(&cuts)?;
        let mut groups: Vec<JsonValue> = Vec::new();
        let b_idx = opts.group_cols.len();
        for (g_idx, (label, indices)) in labels.iter().zip(bins.iter()).enumerate() {
            let a_sub: Vec<f64> = indices.iter().map(|&i| a_values[i]).collect();
            let b_sub: Vec<f64> = indices.iter().map(|&i| b_values[i]).collect();
            let group_seed = opts.seed + 7919 * (b_idx as i64 + 1) + g_idx as i64;
            let mut comp = subset_comparison(&a_sub, &b_sub, opts.n_boot, group_seed, opts.alpha);
            set_field(&mut comp, "label", JsonValue::Str(label.clone()));
            groups.push(comp);
        }
        breakdowns.push(obj(vec![
            ("column", JsonValue::Str(resolved)),
            ("kind", JsonValue::Str("bins".to_string())),
            (
                "edges",
                JsonValue::Array(cuts.iter().map(|e| JsonValue::Float(*e)).collect()),
            ),
            ("skipped_empty", JsonValue::Int(skipped_empty as i64)),
            ("skipped_non_numeric", JsonValue::Int(non_numeric as i64)),
            ("groups", JsonValue::Array(groups)),
        ]));
    }

    let id_list = |ids: &[String]| -> JsonValue {
        JsonValue::Array(ids.iter().map(|s| JsonValue::Str(s.clone())).collect())
    };
    let invalid_block = |rows: &[JsonValue]| -> JsonValue {
        let samples: Vec<JsonValue> = rows.iter().take(20).cloned().collect();
        obj(vec![
            ("count", JsonValue::Int(rows.len() as i64)),
            ("samples", JsonValue::Array(samples)),
        ])
    };
    let targets = obj(vec![
        ("rows_a", JsonValue::Int(bench_a.row_count() as i64)),
        ("rows_b", JsonValue::Int(bench_b.row_count() as i64)),
        ("paired", JsonValue::Int(paired_ids.len() as i64)),
        (
            "only_in_a",
            obj(vec![
                ("count", JsonValue::Int(only_in_a.len() as i64)),
                ("ids", id_list(&only_in_a)),
            ]),
        ),
        (
            "only_in_b",
            obj(vec![
                ("count", JsonValue::Int(only_in_b.len() as i64)),
                ("ids", id_list(&only_in_b)),
            ]),
        ),
        (
            "duplicates_a",
            obj(vec![
                ("count", JsonValue::Int(bench_a.duplicate_ids.len() as i64)),
                ("ids", id_list(&bench_a.duplicate_ids)),
            ]),
        ),
        (
            "duplicates_b",
            obj(vec![
                ("count", JsonValue::Int(bench_b.duplicate_ids.len() as i64)),
                ("ids", id_list(&bench_b.duplicate_ids)),
            ]),
        ),
        ("invalid_scores_a", invalid_block(&bench_a.invalid_rows)),
        ("invalid_scores_b", invalid_block(&bench_b.invalid_rows)),
        (
            "excluded_matched_invalid",
            obj(vec![
                ("count", JsonValue::Int(excluded_invalid.len() as i64)),
                ("ids", id_list(&excluded_invalid)),
            ]),
        ),
    ]);

    let mut warnings: Vec<JsonValue> = Vec::new();
    for w in &table_a.warnings {
        warnings.push(JsonValue::Str(format!("A: {}", w)));
    }
    for w in &table_b.warnings {
        warnings.push(JsonValue::Str(format!("B: {}", w)));
    }

    Ok(obj(vec![
        ("tool", JsonValue::Str(TOOL_NAME.to_string())),
        ("version", JsonValue::Str(VERSION.to_string())),
        (
            "models",
            obj(vec![
                (
                    "a",
                    obj(vec![
                        ("label", JsonValue::Str(label_a)),
                        ("path", JsonValue::Str(table_a.path.clone())),
                        ("id_col", JsonValue::Str(id_col_a)),
                        ("score_col", JsonValue::Str(score_col_a)),
                    ]),
                ),
                (
                    "b",
                    obj(vec![
                        ("label", JsonValue::Str(label_b)),
                        ("path", JsonValue::Str(table_b.path.clone())),
                        ("id_col", JsonValue::Str(id_col_b)),
                        ("score_col", JsonValue::Str(score_col_b)),
                    ]),
                ),
            ]),
        ),
        (
            "parameters",
            obj(vec![
                ("n_boot", JsonValue::Int(opts.n_boot)),
                ("seed", JsonValue::Int(opts.seed)),
                ("alpha", JsonValue::Float(opts.alpha)),
                (
                    "thresholds",
                    obj(vec![
                        ("acceptable", JsonValue::Float(ACCEPTABLE_THRESHOLD)),
                        ("medium", JsonValue::Float(MEDIUM_THRESHOLD)),
                        ("high", JsonValue::Float(HIGH_THRESHOLD)),
                    ]),
                ),
            ]),
        ),
        ("targets", targets),
        ("summary", summary),
        ("breakdowns", JsonValue::Array(breakdowns)),
        ("warnings", JsonValue::Array(warnings)),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_temp(name: &str, content: impl AsRef<[u8]>) -> String {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("cofold_analysis_test_{}_{}", std::process::id(), n));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, content.as_ref()).unwrap();
        path.to_str().unwrap().to_string()
    }

    const TABLE_A: &str = "target_id,format,cdr_h3_len,DockQ\nT1,Fab,10,0.60\nT2,Fab,12,0.70\nT3,VHH,15,0.50\nT4,VHH,20,0.40\nT5,Fab,9,0.30\nT6,Fab,11,0.80\n";
    const TABLE_B: &str = "target_id,format,cdr_h3_len,DockQ\nT1,Fab,10,0.50\nT2,Fab,12,0.65\nT3,VHH,15,0.55\nT4,VHH,20,0.45\nT5,Fab,9,0.30\nT7,VHH,18,0.90\nT7,VHH,18,0.91\n";

    #[test]
    fn dockq_thresholds_are_standard() {
        assert_eq!(ACCEPTABLE_THRESHOLD, 0.23);
        assert_eq!(MEDIUM_THRESHOLD, 0.49);
        assert_eq!(HIGH_THRESHOLD, 0.80);
    }

    #[test]
    fn model_summary_metrics_and_rates() {
        let values = [0.23, 0.49, 0.80, 0.10];
        let stats = model_summary(&values);
        assert_eq!(stats.get("n"), Some(&JsonValue::Int(4)));
        assert!((crate::vals::f_req(stats.get("mean").unwrap()) - 0.405).abs() < 1e-12);
        assert!((crate::vals::f_req(stats.get("median").unwrap()) - 0.36).abs() < 1e-12);
        assert_eq!(crate::vals::f_req(stats.get("min").unwrap()), 0.10);
        assert_eq!(crate::vals::f_req(stats.get("max").unwrap()), 0.80);
        assert!((crate::vals::f_req(stats.get("acceptable_rate").unwrap()) - 0.75).abs() < 1e-12);
        assert!((crate::vals::f_req(stats.get("medium_rate").unwrap()) - 0.50).abs() < 1e-12);
        assert!((crate::vals::f_req(stats.get("high_rate").unwrap()) - 0.25).abs() < 1e-12);
        let empty = model_summary(&[]);
        assert_eq!(empty.get("n"), Some(&JsonValue::Int(0)));
        assert_eq!(empty.get("mean"), Some(&JsonValue::Null));
    }

    #[test]
    fn cdr_bin_labels_and_assignment() {
        assert_eq!(
            cdr_bin_labels(&[11.0, 16.0]).unwrap(),
            vec!["≤11", "12–16", "≥17"]
        );
        assert_eq!(
            cdr_bin_labels(&[8.0, 12.0]).unwrap(),
            vec!["≤8", "9–12", "≥13"]
        );
        assert_eq!(cdr_bin_labels(&[10.5]).unwrap(), vec!["≤10.5", "≥11.5"]);
        assert!(cdr_bin_labels(&[]).is_err());
        let (bins, skipped) = assign_cdr_bins(
            &[None, Some(11.0), Some(11.5), Some(16.0), Some(25.0)],
            &[11.0, 16.0],
        );
        assert_eq!(bins, vec![vec![1], vec![2, 3], vec![4]]);
        assert_eq!(skipped, 1);
    }

    #[test]
    fn compare_tables_inner_join_and_target_diff() {
        let a = write_temp("a.csv", TABLE_A);
        let b = write_temp("b.csv", TABLE_B);
        let opts = CompareOptions {
            n_boot: 500,
            ..CompareOptions::default()
        };
        let result = compare_files(&a, &b, &opts).unwrap();
        let targets = result.get("targets").unwrap();
        assert_eq!(targets.get("rows_a"), Some(&JsonValue::Int(6)));
        assert_eq!(targets.get("rows_b"), Some(&JsonValue::Int(7)));
        assert_eq!(targets.get("paired"), Some(&JsonValue::Int(5)));
        assert_eq!(
            targets.get("only_in_a").unwrap().get("ids"),
            Some(&JsonValue::Array(vec![JsonValue::Str("T6".to_string())]))
        );
        assert_eq!(
            targets.get("only_in_b").unwrap().get("ids"),
            Some(&JsonValue::Array(vec![JsonValue::Str("T7".to_string())]))
        );
        assert_eq!(
            targets.get("duplicates_b").unwrap().get("count"),
            Some(&JsonValue::Int(1))
        );
        let summary = result.get("summary").unwrap();
        assert_eq!(summary.get("n"), Some(&JsonValue::Int(5)));
        let diff = summary.get("difference").unwrap();
        assert_eq!(
            diff.get("definition"),
            Some(&JsonValue::Str("model_a - model_b".to_string()))
        );
        assert!((crate::vals::f_req(diff.get("mean").unwrap()) - 0.01).abs() < 1e-12);
        assert!(!crate::vals::b_req(diff.get("significant").unwrap()));
        assert_eq!(diff.get("t_df"), Some(&JsonValue::Int(4)));
    }

    #[test]
    fn compare_tables_stratified_breakdowns() {
        let a = write_temp("a.csv", TABLE_A);
        let b = write_temp("b.csv", TABLE_B);
        let opts = CompareOptions {
            group_cols: vec!["format".to_string()],
            cdr_col: Some("cdr_h3_len".to_string()),
            n_boot: 300,
            seed: 1,
            ..CompareOptions::default()
        };
        let result = compare_files(&a, &b, &opts).unwrap();
        let breakdowns = result.get("breakdowns").unwrap().as_array().unwrap();
        assert_eq!(breakdowns.len(), 2);
        let fmt = &breakdowns[0];
        assert_eq!(fmt.get("kind"), Some(&JsonValue::Str("group".to_string())));
        let groups = fmt.get("groups").unwrap().as_array().unwrap();
        let labels: Vec<&str> = groups
            .iter()
            .map(|g| crate::vals::s_req(g.get("label").unwrap()))
            .collect();
        assert_eq!(labels, vec!["Fab", "VHH"]);
        assert_eq!(groups[0].get("n"), Some(&JsonValue::Int(3)));
        assert!(
            (crate::vals::f_req(groups[0].get("difference").unwrap().get("mean").unwrap()) - 0.05)
                .abs()
                < 1e-12
        );
        assert_eq!(groups[1].get("n"), Some(&JsonValue::Int(2)));
        assert!(
            (crate::vals::f_req(groups[1].get("difference").unwrap().get("mean").unwrap()) + 0.05)
                .abs()
                < 1e-12
        );
        let cdr = &breakdowns[1];
        let cdr_groups = cdr.get("groups").unwrap().as_array().unwrap();
        let cdr_labels: Vec<&str> = cdr_groups
            .iter()
            .map(|g| crate::vals::s_req(g.get("label").unwrap()))
            .collect();
        assert_eq!(cdr_labels, vec!["≤11", "12–16", "≥17"]);
        let ns: Vec<i64> = cdr_groups
            .iter()
            .map(|g| crate::vals::i_req(g.get("n").unwrap()))
            .collect();
        assert_eq!(ns, vec![2, 2, 1]);
        let single = cdr_groups[2].get("difference").unwrap();
        assert_eq!(single.get("ci_low"), Some(&JsonValue::Null));
        assert_eq!(single.get("p_value"), Some(&JsonValue::Null));
        assert!((crate::vals::f_req(single.get("mean").unwrap()) + 0.05).abs() < 1e-12);
        assert_eq!(cdr.get("skipped_empty"), Some(&JsonValue::Int(0)));
    }

    #[test]
    fn compare_result_is_deterministic_and_labels_from_stem() {
        let a = write_temp("a.csv", TABLE_A);
        let b = write_temp("b.csv", TABLE_B);
        let opts = CompareOptions {
            group_cols: vec!["format".to_string()],
            n_boot: 400,
            seed: 99,
            ..CompareOptions::default()
        };
        let first = compare_files(&a, &b, &opts).unwrap();
        let second = compare_files(&a, &b, &opts).unwrap();
        assert_eq!(first, second);
        assert_eq!(
            first.get("models").unwrap().get("a").unwrap().get("label"),
            Some(&JsonValue::Str("a".to_string()))
        );
    }

    #[test]
    fn invalid_scores_are_counted_and_excluded() {
        let a = write_temp(
            "a.csv",
            "target_id,DockQ\nT1,0.50\nT2,nan\nT3,\nT4,not-a-number\nT5,0.60\nT6,0.70\nT7,0.30\nT8,0.40\n",
        );
        let b = write_temp(
            "b.csv",
            "target_id,DockQ\nT1,0.55\nT2,0.60\nT3,0.40\nT4,0.45\nT5,inf\nT6,-inf\nT7,0.35\nT8,0.45\n",
        );
        let opts = CompareOptions {
            n_boot: 100,
            seed: 1,
            ..CompareOptions::default()
        };
        let result = compare_files(&a, &b, &opts).unwrap();
        let targets = result.get("targets").unwrap();
        assert_eq!(targets.get("paired"), Some(&JsonValue::Int(3)));
        assert_eq!(
            targets.get("invalid_scores_a").unwrap().get("count"),
            Some(&JsonValue::Int(3))
        );
        let samples = targets
            .get("invalid_scores_a")
            .unwrap()
            .get("samples")
            .unwrap()
            .as_array()
            .unwrap();
        let reasons: Vec<&str> = samples
            .iter()
            .map(|s| crate::vals::s_req(s.get("reason").unwrap()))
            .collect();
        assert_eq!(reasons, vec!["nan", "empty", "not-a-number"]);
        assert_eq!(
            targets.get("invalid_scores_b").unwrap().get("count"),
            Some(&JsonValue::Int(2))
        );
        let excluded = targets.get("excluded_matched_invalid").unwrap();
        assert_eq!(excluded.get("count"), Some(&JsonValue::Int(5)));
        let ids: Vec<&str> = excluded
            .get("ids")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(crate::vals::s_req)
            .collect();
        assert_eq!(ids, vec!["T2", "T3", "T4", "T5", "T6"]);
    }

    #[test]
    fn compare_validates_parameters() {
        let a = write_temp("a.csv", TABLE_A);
        let b = write_temp("b.csv", TABLE_B);
        assert!(compare_files(
            &a,
            &b,
            &CompareOptions {
                n_boot: 0,
                ..CompareOptions::default()
            }
        )
        .is_err());
        assert!(compare_files(
            &a,
            &b,
            &CompareOptions {
                alpha: 1.5,
                ..CompareOptions::default()
            }
        )
        .is_err());
        let opts = CompareOptions {
            cdr_col: Some("cdr_h3_len".to_string()),
            cdr_bins: vec![],
            ..CompareOptions::default()
        };
        assert!(compare_files(&a, &b, &opts).is_err());
    }

    #[test]
    fn build_benchmark_reports_missing_id() {
        let path = write_temp("a.csv", "target_id,DockQ\n,0.5\nT1,0.6\n");
        let table = load_table(&path).unwrap();
        let bench = build_benchmark(&table, "target_id", "DockQ").unwrap();
        assert_eq!(bench.scores.len(), 1);
        assert_eq!(bench.scores["T1"], 0.6);
        assert_eq!(
            bench.invalid_rows[0].get("reason"),
            Some(&JsonValue::Str("missing-id".to_string()))
        );
    }

    #[test]
    fn compare_requires_at_least_two_pairs() {
        let a = write_temp("a.csv", "target_id,DockQ\nT1,0.5\nT2,0.6\n");
        let b = write_temp("b.csv", "target_id,DockQ\nT1,0.55\nT9,0.61\n");
        let err = compare_files(
            &a,
            &b,
            &CompareOptions {
                n_boot: 100,
                ..CompareOptions::default()
            },
        )
        .unwrap_err();
        assert!(err.0.contains("at least 2 paired targets"));
    }

    #[test]
    fn compare_unknown_group_column_raises() {
        let a = write_temp("a.csv", TABLE_A);
        let b = write_temp("b.csv", TABLE_B);
        let opts = CompareOptions {
            group_cols: vec!["nope".to_string()],
            n_boot: 100,
            ..CompareOptions::default()
        };
        let err = compare_files(&a, &b, &opts).unwrap_err();
        assert!(err.0.contains("not found"));
    }

    #[test]
    fn compare_accepts_json_input_and_explicit_columns() {
        let a = write_temp(
            "a.json",
            "[{\"complex\": \"T1\", \"value\": 0.5}, {\"complex\": \"T2\", \"value\": 0.6}, {\"complex\": \"T3\", \"value\": 0.7}]",
        );
        let b = write_temp(
            "b.jsonl",
            "{\"complex\": \"T1\", \"value\": 0.55}\n{\"complex\": \"T2\", \"value\": 0.58}\n{\"complex\": \"T3\", \"value\": 0.72}\n",
        );
        let opts = CompareOptions {
            id_col: Some("complex".to_string()),
            score_col: Some("value".to_string()),
            n_boot: 200,
            seed: 5,
            ..CompareOptions::default()
        };
        let result = compare_files(&a, &b, &opts).unwrap();
        assert_eq!(
            result.get("targets").unwrap().get("paired"),
            Some(&JsonValue::Int(3))
        );
        let mean_diff = crate::vals::f_req(
            result
                .get("summary")
                .unwrap()
                .get("difference")
                .unwrap()
                .get("mean")
                .unwrap(),
        );
        assert!((mean_diff + 0.0166667).abs() / 0.0166667 < 1e-4);
    }
}
