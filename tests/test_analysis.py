from __future__ import annotations

import pytest

from cofold_eval.analysis import (
    DOCKQ_THRESHOLDS,
    assign_cdr_bins,
    build_benchmark,
    cdr_bin_labels,
    compare_files,
    compare_tables,
    model_summary,
)
from cofold_eval.data import DataError, load_table

TABLE_A = """target_id,format,cdr_h3_len,DockQ
T1,Fab,10,0.60
T2,Fab,12,0.70
T3,VHH,15,0.50
T4,VHH,20,0.40
T5,Fab,9,0.30
T6,Fab,11,0.80
"""

TABLE_B = """target_id,format,cdr_h3_len,DockQ
T1,Fab,10,0.50
T2,Fab,12,0.65
T3,VHH,15,0.55
T4,VHH,20,0.45
T5,Fab,9,0.30
T7,VHH,18,0.90
T7,VHH,18,0.91
"""


def _write(tmp_path, name, text):
    path = tmp_path / name
    path.write_text(text, encoding="utf-8")
    return path


def test_dockq_thresholds_are_standard():
    assert DOCKQ_THRESHOLDS == {"acceptable": 0.23, "medium": 0.49, "high": 0.80}


def test_model_summary_metrics_and_rates():
    stats = model_summary([0.23, 0.49, 0.80, 0.10])
    assert stats["n"] == 4
    assert stats["mean"] == pytest.approx(0.405)
    assert stats["median"] == pytest.approx(0.36)
    assert stats["min"] == pytest.approx(0.10)
    assert stats["max"] == pytest.approx(0.80)
    assert stats["acceptable_rate"] == pytest.approx(0.75)
    assert stats["medium_rate"] == pytest.approx(0.50)
    assert stats["high_rate"] == pytest.approx(0.25)
    empty = model_summary([])
    assert empty["n"] == 0 and empty["mean"] is None


def test_cdr_bin_labels_and_assignment():
    assert cdr_bin_labels((11, 16)) == ["≤11", "12–16", "≥17"]
    assert cdr_bin_labels((8, 12)) == ["≤8", "9–12", "≥13"]
    assert cdr_bin_labels((10.5,)) == ["≤10.5", "≥11.5"]
    with pytest.raises(ValueError):
        cdr_bin_labels(())

    bins, skipped = assign_cdr_bins([None, 11.0, 11.5, 16.0, 25.0], (11, 16))
    assert bins == [[1], [2, 3], [4]]
    assert skipped == 1


def test_compare_tables_inner_join_and_target_diff(tmp_path):
    table_a = load_table(_write(tmp_path, "a.csv", TABLE_A))
    table_b = load_table(_write(tmp_path, "b.csv", TABLE_B))
    result = compare_tables(table_a, table_b, n_boot=500, seed=42)

    targets = result["targets"]
    assert targets["rows_a"] == 6
    assert targets["rows_b"] == 7
    assert targets["paired"] == 5
    assert targets["only_in_a"] == {"count": 1, "ids": ["T6"]}
    assert targets["only_in_b"] == {"count": 1, "ids": ["T7"]}
    assert targets["duplicates_a"] == {"count": 0, "ids": []}
    assert targets["duplicates_b"] == {"count": 1, "ids": ["T7"]}
    assert targets["invalid_scores_a"]["count"] == 0
    assert targets["invalid_scores_b"]["count"] == 0

    summary = result["summary"]
    assert summary["n"] == 5
    # means over the 5 paired targets only
    assert summary["model_a"]["mean"] == pytest.approx((0.60 + 0.70 + 0.50 + 0.40 + 0.30) / 5)
    assert summary["model_b"]["mean"] == pytest.approx((0.50 + 0.65 + 0.55 + 0.45 + 0.30) / 5)
    diff = summary["difference"]
    assert diff["definition"] == "model_a - model_b"
    assert diff["mean"] == pytest.approx(0.01)
    assert diff["ci_low"] < diff["mean"] < diff["ci_high"]
    assert diff["significant"] is False
    assert diff["t_df"] == 4


def test_compare_tables_stratified_breakdowns(tmp_path):
    table_a = load_table(_write(tmp_path, "a.csv", TABLE_A))
    table_b = load_table(_write(tmp_path, "b.csv", TABLE_B))
    result = compare_tables(
        table_a,
        table_b,
        group_cols=["format"],
        cdr_col="cdr_h3_len",
        n_boot=300,
        seed=1,
    )
    assert [bd["column"] for bd in result["breakdowns"]] == ["format", "cdr_h3_len"]

    fmt = result["breakdowns"][0]
    assert fmt["kind"] == "group"
    by_label = {g["label"]: g for g in fmt["groups"]}
    assert set(by_label) == {"Fab", "VHH"}
    assert by_label["Fab"]["n"] == 3
    assert by_label["Fab"]["difference"]["mean"] == pytest.approx(0.05)
    assert by_label["VHH"]["n"] == 2
    assert by_label["VHH"]["difference"]["mean"] == pytest.approx(-0.05)

    cdr = result["breakdowns"][1]
    assert cdr["kind"] == "bins"
    labels = [g["label"] for g in cdr["groups"]]
    assert labels == ["≤11", "12–16", "≥17"]
    assert [g["n"] for g in cdr["groups"]] == [2, 2, 1]
    # a single-target bin has no CI / p-value
    single = cdr["groups"][2]
    assert single["n"] == 1
    assert single["difference"]["ci_low"] is None
    assert single["difference"]["p_value"] is None
    assert single["difference"]["mean"] == pytest.approx(-0.05)
    assert cdr["skipped_empty"] == 0 and cdr["skipped_non_numeric"] == 0


def test_compare_result_is_deterministic(tmp_path):
    path_a = _write(tmp_path, "a.csv", TABLE_A)
    path_b = _write(tmp_path, "b.csv", TABLE_B)
    first = compare_files(path_a, path_b, group_cols=["format"], n_boot=400, seed=99)
    second = compare_files(path_a, path_b, group_cols=["format"], n_boot=400, seed=99)
    assert first == second
    assert first["models"]["a"]["label"] == "a"
    assert first["models"]["b"]["label"] == "b"


def test_invalid_scores_are_counted_and_excluded(tmp_path):
    table_a = load_table(
        _write(
            tmp_path,
            "a.csv",
            "target_id,DockQ\nT1,0.50\nT2,nan\nT3,\nT4,not-a-number\nT5,0.60\nT6,0.70\nT7,0.30\nT8,0.40\n",
        )
    )
    table_b = load_table(
        _write(
            tmp_path,
            "b.csv",
            "target_id,DockQ\nT1,0.55\nT2,0.60\nT3,0.40\nT4,0.45\nT5,inf\nT6,-inf\nT7,0.35\nT8,0.45\n",
        )
    )
    result = compare_tables(table_a, table_b, n_boot=100, seed=1)
    targets = result["targets"]
    assert targets["paired"] == 3  # T1, T7, T8
    assert targets["invalid_scores_a"]["count"] == 3  # T2 nan, T3 empty, T4 text
    assert [s["reason"] for s in targets["invalid_scores_a"]["samples"]] == [
        "nan",
        "empty",
        "not-a-number",
    ]
    assert targets["invalid_scores_b"]["count"] == 2  # T5 inf, T6 -inf
    assert targets["excluded_matched_invalid"] == {
        "count": 5,
        "ids": ["T2", "T3", "T4", "T5", "T6"],
    }
    # only the 3 valid pairs contribute to the means
    assert result["summary"]["model_a"]["mean"] == pytest.approx((0.50 + 0.30 + 0.40) / 3)
    assert result["summary"]["model_b"]["mean"] == pytest.approx((0.55 + 0.35 + 0.45) / 3)


def test_compare_validates_parameters(tmp_path):
    path_a = _write(tmp_path, "a.csv", TABLE_A)
    path_b = _write(tmp_path, "b.csv", TABLE_B)
    with pytest.raises(DataError):
        compare_files(path_a, path_b, n_boot=0)
    with pytest.raises(DataError):
        compare_files(path_a, path_b, alpha=1.5)
    with pytest.raises(DataError):
        compare_files(path_a, path_b, cdr_col="cdr_h3_len", cdr_bins=())


def test_build_benchmark_reports_missing_id(tmp_path):
    table = load_table(_write(tmp_path, "a.csv", "target_id,DockQ\n,0.5\nT1,0.6\n"))
    bench = build_benchmark(table, "target_id", "DockQ")
    assert bench.scores == {"T1": 0.6}
    assert bench.invalid_rows[0]["reason"] == "missing-id"


def test_compare_requires_at_least_two_pairs(tmp_path):
    path_a = _write(tmp_path, "a.csv", "target_id,DockQ\nT1,0.5\nT2,0.6\n")
    path_b = _write(tmp_path, "b.csv", "target_id,DockQ\nT1,0.55\nT9,0.61\n")
    with pytest.raises(DataError, match="at least 2 paired targets"):
        compare_files(path_a, path_b, n_boot=100)


def test_compare_unknown_group_column_raises(tmp_path):
    path_a = _write(tmp_path, "a.csv", TABLE_A)
    path_b = _write(tmp_path, "b.csv", TABLE_B)
    with pytest.raises(DataError, match="not found"):
        compare_files(path_a, path_b, group_cols=["nope"], n_boot=100)


def test_compare_accepts_json_input_and_explicit_columns(tmp_path):
    path_a = _write(
        tmp_path,
        "a.json",
        '[{"complex": "T1", "value": 0.5}, {"complex": "T2", "value": 0.6}, {"complex": "T3", "value": 0.7}]',
    )
    path_b = _write(
        tmp_path,
        "b.jsonl",
        '{"complex": "T1", "value": 0.55}\n{"complex": "T2", "value": 0.58}\n{"complex": "T3", "value": 0.72}\n',
    )
    result = compare_files(path_a, path_b, id_col="complex", score_col="value", n_boot=200, seed=5)
    assert result["targets"]["paired"] == 3
    assert result["summary"]["difference"]["mean"] == pytest.approx(-0.0166667, rel=1e-4)
