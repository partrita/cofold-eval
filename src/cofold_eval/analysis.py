"""Paired benchmark comparison: inner join, summaries, bootstrap, stratified breakdowns."""

from __future__ import annotations

import math
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from . import __version__
from .data import (
    ID_CANDIDATES,
    SCORE_CANDIDATES,
    DataError,
    Table,
    load_table,
    resolve_column,
)
from .stats import (
    mean,
    median,
    paired_bootstrap,
    paired_t_test,
    spearman,
    stdev,
)

#: Standard DockQ quality thresholds (Basu & Wallner, PLoS ONE 2016).
DOCKQ_THRESHOLDS: dict[str, float] = {
    "acceptable": 0.23,
    "medium": 0.49,
    "high": 0.80,
}

DEFAULT_CDR_BINS: tuple[float, ...] = (11.0, 16.0)


@dataclass
class Benchmark:
    """One model's benchmark table indexed by target ID."""

    table: Table
    id_col: str
    score_col: str
    scores: dict[str, float]
    row_by_id: dict[str, dict[str, str]]
    invalid_rows: list[dict[str, Any]]
    duplicate_ids: list[str]
    id_order: list[str]

    @property
    def row_count(self) -> int:
        return len(self.table.rows)


def _parse_score(raw: str) -> tuple[float | None, str | None]:
    text = raw.strip()
    if text == "":
        return None, "empty"
    try:
        value = float(text)
    except ValueError:
        return None, "not-a-number"
    if math.isnan(value):
        return None, "nan"
    if math.isinf(value):
        return None, "inf"
    return value, None


def build_benchmark(table: Table, id_col: str, score_col: str) -> Benchmark:
    scores: dict[str, float] = {}
    row_by_id: dict[str, dict[str, str]] = {}
    invalid_rows: list[dict[str, Any]] = []
    duplicates: list[str] = []
    id_order: list[str] = []

    for index, row in enumerate(table.rows, start=1):
        target_id = row.get(id_col, "").strip()
        if target_id == "":
            invalid_rows.append(
                {"row": index, "id": "", "value": row.get(score_col, ""), "reason": "missing-id"}
            )
            continue
        if target_id in row_by_id:
            if target_id not in duplicates:
                duplicates.append(target_id)
            continue
        id_order.append(target_id)
        row_by_id[target_id] = row
        value, reason = _parse_score(row.get(score_col, ""))
        if value is None:
            invalid_rows.append(
                {
                    "row": index,
                    "id": target_id,
                    "value": row.get(score_col, ""),
                    "reason": reason,
                }
            )
            continue
        scores[target_id] = value

    return Benchmark(
        table=table,
        id_col=id_col,
        score_col=score_col,
        scores=scores,
        row_by_id=row_by_id,
        invalid_rows=invalid_rows,
        duplicate_ids=duplicates,
        id_order=id_order,
    )


def _column_lookup(table: Table, name: str) -> str | None:
    if name in table.columns:
        return name
    folded = {col.casefold(): col for col in table.columns}
    return folded.get(name.casefold())


def model_summary(values: Sequence[float]) -> dict[str, Any]:
    n = len(values)
    if n == 0:
        return {
            "n": 0,
            "mean": None,
            "median": None,
            "std": None,
            "min": None,
            "max": None,
            "acceptable_rate": None,
            "medium_rate": None,
            "high_rate": None,
        }
    return {
        "n": n,
        "mean": mean(values),
        "median": median(values),
        "std": stdev(values),
        "min": min(values),
        "max": max(values),
        "acceptable_rate": sum(v >= DOCKQ_THRESHOLDS["acceptable"] for v in values) / n,
        "medium_rate": sum(v >= DOCKQ_THRESHOLDS["medium"] for v in values) / n,
        "high_rate": sum(v >= DOCKQ_THRESHOLDS["high"] for v in values) / n,
    }


def _difference_summary(
    a_values: Sequence[float],
    b_values: Sequence[float],
    n_boot: int,
    seed: int,
    alpha: float,
) -> dict[str, Any]:
    diffs = [a - b for a, b in zip(a_values, b_values, strict=True)]
    n = len(diffs)
    if n < 2:
        return {
            "n": n,
            "definition": "model_a - model_b",
            "mean": mean(diffs) if diffs else None,
            "median": median(diffs) if diffs else None,
            "ci_low": None,
            "ci_high": None,
            "p_value": None,
            "significant": None,
            "boot_se": None,
            "prob_a_better": None,
            "t_stat": None,
            "t_df": None,
            "t_p_value": None,
            "spearman_rho": None,
            "spearman_p": None,
        }
    boot = paired_bootstrap(diffs, n_boot=n_boot, seed=seed, alpha=alpha)
    t_res = paired_t_test(diffs)
    rho, rho_p = spearman(a_values, b_values)
    return {
        "n": n,
        "definition": "model_a - model_b",
        "mean": boot["mean_diff"],
        "median": median(diffs),
        "ci_low": boot["ci_low"],
        "ci_high": boot["ci_high"],
        "p_value": boot["p_value"],
        "significant": boot["significant"],
        "boot_se": boot["boot_se"],
        "prob_a_better": boot["prob_a_better"],
        "t_stat": t_res["t_stat"],
        "t_df": t_res["df"],
        "t_p_value": t_res["t_p_value"],
        "spearman_rho": None if math.isnan(rho) else rho,
        "spearman_p": None if math.isnan(rho_p) else rho_p,
        "n_boot": n_boot,
        "seed": seed,
        "alpha": alpha,
    }


def subset_comparison(
    a_values: Sequence[float],
    b_values: Sequence[float],
    n_boot: int,
    seed: int,
    alpha: float,
) -> dict[str, Any]:
    return {
        "n": len(a_values),
        "model_a": model_summary(a_values),
        "model_b": model_summary(b_values),
        "difference": _difference_summary(a_values, b_values, n_boot, seed, alpha),
    }


def _fmt_edge(value: float) -> str:
    if float(value).is_integer():
        return str(int(value))
    return f"{value:g}"


def cdr_bin_labels(edges: Sequence[float]) -> list[str]:
    """Labels for inclusive integer upper-bound edges, e.g. (11, 16) -> ≤11, 12–16, ≥17."""
    cuts = sorted(float(e) for e in edges)
    if not cuts:
        raise ValueError("cdr bins need at least one edge")
    labels = [f"≤{_fmt_edge(cuts[0])}"]
    for prev, cur in zip(cuts, cuts[1:], strict=False):
        labels.append(f"{_fmt_edge(prev + 1)}–{_fmt_edge(cur)}")
    labels.append(f"≥{_fmt_edge(cuts[-1] + 1)}")
    return labels


def assign_cdr_bins(values: Sequence[float | None], edges: Sequence[float]) -> tuple[list[list[int]], int]:
    """Assign each non-missing CDR length to a bin index. Returns (indices per bin, skipped)."""
    cuts = sorted(float(e) for e in edges)
    bins: list[list[int]] = [[] for _ in range(len(cuts) + 1)]
    skipped = 0
    for idx, value in enumerate(values):
        if value is None:
            skipped += 1
            continue
        placed = False
        for bin_idx, edge in enumerate(cuts):
            if value <= edge:
                bins[bin_idx].append(idx)
                placed = True
                break
        if not placed:
            bins[-1].append(idx)
    return bins, skipped


def _sort_group_labels(labels: Sequence[str]) -> list[str]:
    numeric: dict[str, float] = {}
    all_numeric = True
    for label in labels:
        try:
            numeric[label] = float(label)
        except ValueError:
            all_numeric = False
            break
    if all_numeric:
        return sorted(labels, key=lambda label: numeric[label])
    return sorted(labels, key=lambda label: label.casefold())


def compare_files(
    path_a: str | Path,
    path_b: str | Path,
    **kwargs: Any,
) -> dict[str, Any]:
    """Load two benchmark files and compare them with :func:`compare_tables`."""
    table_a = load_table(path_a)
    table_b = load_table(path_b)
    return compare_tables(table_a, table_b, **kwargs)


def compare_tables(
    table_a: Table,
    table_b: Table,
    *,
    id_col: str | None = None,
    score_col: str | None = None,
    label_a: str | None = None,
    label_b: str | None = None,
    group_cols: Sequence[str] = (),
    cdr_col: str | None = None,
    cdr_bins: Sequence[float] = DEFAULT_CDR_BINS,
    n_boot: int = 20_000,
    seed: int = 42,
    alpha: float = 0.05,
) -> dict[str, Any]:
    """Compare model A against model B on the paired (inner-joined) target set.

    The difference is always defined as ``model_a - model_b`` per target.
    """
    if n_boot < 1:
        raise DataError("--n-boot must be >= 1")
    if not 0.0 < alpha < 1.0:
        raise DataError("--alpha must be between 0 and 1")
    cuts = sorted(float(e) for e in cdr_bins) if cdr_col else []
    if cdr_col and not cuts:
        raise DataError("--cdr-bins needs at least one edge value")

    id_col_a = resolve_column(table_a, id_col, "target ID", ID_CANDIDATES, "id-col")
    id_col_b = resolve_column(table_b, id_col, "target ID", ID_CANDIDATES, "id-col")
    score_col_a = resolve_column(table_a, score_col, "score", SCORE_CANDIDATES, "score-col")
    score_col_b = resolve_column(table_b, score_col, "score", SCORE_CANDIDATES, "score-col")

    bench_a = build_benchmark(table_a, id_col_a, score_col_a)
    bench_b = build_benchmark(table_b, id_col_b, score_col_b)

    label_a = label_a or table_a.path.stem
    label_b = label_b or table_b.path.stem

    paired_ids: list[str] = []
    only_in_a: list[str] = []
    excluded_invalid: list[str] = []
    for target_id in bench_a.id_order:
        if target_id not in bench_b.row_by_id:
            only_in_a.append(target_id)
            continue
        if target_id in bench_a.scores and target_id in bench_b.scores:
            paired_ids.append(target_id)
        else:
            excluded_invalid.append(target_id)
    only_in_b = [target_id for target_id in bench_b.id_order if target_id not in bench_a.row_by_id]

    if len(paired_ids) < 2:
        raise DataError(
            f"need at least 2 paired targets with valid scores, found {len(paired_ids)} "
            f"(only in A: {len(only_in_a)}, only in B: {len(only_in_b)}, "
            f"excluded invalid: {len(excluded_invalid)})"
        )

    a_values = [bench_a.scores[tid] for tid in paired_ids]
    b_values = [bench_b.scores[tid] for tid in paired_ids]

    summary = subset_comparison(a_values, b_values, n_boot, seed, alpha)
    summary["label_a"] = label_a
    summary["label_b"] = label_b

    # Resolve requested stratification columns against either table (A first).
    breakdowns: list[dict[str, Any]] = []

    def meta_values(requested: str) -> tuple[list[str], str]:
        col_a = _column_lookup(table_a, requested)
        col_b = _column_lookup(table_b, requested)
        if col_a is None and col_b is None:
            raise DataError(
                f"column '{requested}' not found in either table. "
                f"A columns: {', '.join(table_a.columns)}; "
                f"B columns: {', '.join(table_b.columns)}"
            )
        resolved = col_a or col_b
        values: list[str] = []
        for tid in paired_ids:
            va = bench_a.row_by_id[tid].get(col_a, "") if col_a else ""
            vb = bench_b.row_by_id[tid].get(col_b, "") if col_b else ""
            value = va.strip() if va and va.strip() != "" else vb.strip()
            values.append(value)
        return values, resolved

    for b_idx, requested in enumerate(group_cols):
        values, resolved = meta_values(requested)
        grouped: dict[str, list[int]] = {}
        for idx, value in enumerate(values):
            grouped.setdefault(value if value != "" else "(empty)", []).append(idx)
        groups: list[dict[str, Any]] = []
        for g_idx, label in enumerate(_sort_group_labels(list(grouped))):
            indices = grouped[label]
            comp = subset_comparison(
                [a_values[i] for i in indices],
                [b_values[i] for i in indices],
                n_boot,
                seed + 7919 * (b_idx + 1) + g_idx,
                alpha,
            )
            comp["label"] = label
            groups.append(comp)
        breakdowns.append(
            {
                "column": resolved,
                "kind": "group",
                "groups": groups,
            }
        )

    if cdr_col:
        raw_values, resolved = meta_values(cdr_col)
        numeric_values: list[float | None] = []
        non_numeric = 0
        for value in raw_values:
            if value == "":
                numeric_values.append(None)
                continue
            try:
                numeric_values.append(float(value))
            except ValueError:
                numeric_values.append(None)
                non_numeric += 1
        bins, skipped_empty = assign_cdr_bins(numeric_values, cuts)
        labels = cdr_bin_labels(cuts)
        groups = []
        b_idx = len(group_cols)
        for g_idx, (label, indices) in enumerate(zip(labels, bins, strict=True)):
            comp = subset_comparison(
                [a_values[i] for i in indices],
                [b_values[i] for i in indices],
                n_boot,
                seed + 7919 * (b_idx + 1) + g_idx,
                alpha,
            )
            comp["label"] = label
            groups.append(comp)
        breakdowns.append(
            {
                "column": resolved,
                "kind": "bins",
                "edges": cuts,
                "skipped_empty": skipped_empty,
                "skipped_non_numeric": non_numeric,
                "groups": groups,
            }
        )

    targets = {
        "rows_a": bench_a.row_count,
        "rows_b": bench_b.row_count,
        "paired": len(paired_ids),
        "only_in_a": {"count": len(only_in_a), "ids": only_in_a},
        "only_in_b": {"count": len(only_in_b), "ids": only_in_b},
        "duplicates_a": {"count": len(bench_a.duplicate_ids), "ids": bench_a.duplicate_ids},
        "duplicates_b": {"count": len(bench_b.duplicate_ids), "ids": bench_b.duplicate_ids},
        "invalid_scores_a": {
            "count": len(bench_a.invalid_rows),
            "samples": bench_a.invalid_rows[:20],
        },
        "invalid_scores_b": {
            "count": len(bench_b.invalid_rows),
            "samples": bench_b.invalid_rows[:20],
        },
        "excluded_matched_invalid": {"count": len(excluded_invalid), "ids": excluded_invalid},
    }

    return {
        "tool": "cofold-eval",
        "version": __version__,
        "models": {
            "a": {"label": label_a, "path": str(table_a.path), "id_col": id_col_a, "score_col": score_col_a},
            "b": {"label": label_b, "path": str(table_b.path), "id_col": id_col_b, "score_col": score_col_b},
        },
        "parameters": {
            "n_boot": n_boot,
            "seed": seed,
            "alpha": alpha,
            "thresholds": dict(DOCKQ_THRESHOLDS),
        },
        "targets": targets,
        "summary": summary,
        "breakdowns": breakdowns,
        "warnings": [f"A: {w}" for w in table_a.warnings] + [f"B: {w}" for w in table_b.warnings],
    }
