from __future__ import annotations

import json

import pytest

from cofold_eval.data import DataError, load_table, resolve_column


def test_load_csv_basic(tmp_path):
    path = tmp_path / "scores.csv"
    path.write_text("target_id,DockQ\nAAA_1,0.42\nBBB_1,0.81\n", encoding="utf-8")
    table = load_table(path)
    assert table.fmt == "csv"
    assert table.columns == ["target_id", "DockQ"]
    assert [row["target_id"] for row in table.rows] == ["AAA_1", "BBB_1"]
    assert table.rows[1]["DockQ"] == "0.81"


def test_load_csv_strips_bom_and_whitespace(tmp_path):
    path = tmp_path / "bom.csv"
    path.write_bytes("\ufeff target_id , DockQ \r\n A , 0.5 \r\n".encode())
    table = load_table(path)
    assert table.columns == ["target_id", "DockQ"]
    assert table.rows == [{"target_id": "A", "DockQ": "0.5"}]


def test_load_csv_sniffs_semicolon_and_pipe(tmp_path):
    semi = tmp_path / "semi.csv"
    semi.write_text("target_id;DockQ;format\nA;0.5;Fab\nB;0.6;VHH\n", encoding="utf-8")
    assert load_table(semi).columns == ["target_id", "DockQ", "format"]

    pipe = tmp_path / "pipe.csv"
    pipe.write_text("target_id|DockQ\nA|0.5\nB|0.6\n", encoding="utf-8")
    table = load_table(pipe)
    assert table.columns == ["target_id", "DockQ"]
    assert table.rows[0]["DockQ"] == "0.5"


def test_load_tsv(tmp_path):
    path = tmp_path / "scores.tsv"
    path.write_text("target_id\tDockQ\nA\t0.5\n", encoding="utf-8")
    table = load_table(path)
    assert table.fmt == "tsv"
    assert table.columns == ["target_id", "DockQ"]
    assert table.rows == [{"target_id": "A", "DockQ": "0.5"}]


def test_load_csv_skips_blank_lines_and_warns_on_extra_cells(tmp_path):
    path = tmp_path / "messy.csv"
    path.write_text("target_id,DockQ\n\nA,0.5,extra\n\nB,0.6\n", encoding="utf-8")
    table = load_table(path)
    assert len(table.rows) == 2
    assert any("blank line" in w for w in table.warnings)
    assert any("extra cell" in w for w in table.warnings)


def test_load_json_variants(tmp_path):
    as_list = tmp_path / "list.json"
    as_list.write_text(
        json.dumps(
            [
                {"target_id": "A", "DockQ": 0.51, "notes": None},
                {"target_id": "B", "DockQ": 0.77, "format": "VHH"},
            ]
        ),
        encoding="utf-8",
    )
    table = load_table(as_list)
    assert table.fmt == "json"
    assert table.columns == ["target_id", "DockQ", "notes", "format"]
    assert table.rows[0] == {"target_id": "A", "DockQ": "0.51", "notes": "", "format": ""}
    assert table.rows[1]["format"] == "VHH"

    wrapped = tmp_path / "wrapped.json"
    wrapped.write_text(
        json.dumps({"model": "x", "results": [{"target_id": "A", "DockQ": 0.4}]}), encoding="utf-8"
    )
    assert load_table(wrapped).rows == [{"target_id": "A", "DockQ": "0.4"}]


def test_load_jsonl(tmp_path):
    path = tmp_path / "scores.jsonl"
    path.write_text(
        '{"target_id": "A", "DockQ": 0.5}\n\n{"target_id": "B", "DockQ": 0.7}\n', encoding="utf-8"
    )
    table = load_table(path)
    assert table.fmt == "jsonl"
    assert [row["target_id"] for row in table.rows] == ["A", "B"]


def test_load_errors(tmp_path):
    with pytest.raises(DataError):
        load_table(tmp_path / "missing.csv")

    empty = tmp_path / "empty.csv"
    empty.write_text("", encoding="utf-8")
    with pytest.raises(DataError):
        load_table(empty)

    header_only = tmp_path / "header.csv"
    header_only.write_text("target_id,DockQ\n", encoding="utf-8")
    with pytest.raises(DataError):
        load_table(header_only)

    dup = tmp_path / "dup.csv"
    dup.write_text("target_id,DockQ,DockQ\nA,0.5,0.5\n", encoding="utf-8")
    with pytest.raises(DataError):
        load_table(dup)

    bad = tmp_path / "scores.xlsx"
    bad.write_text("x", encoding="utf-8")
    with pytest.raises(DataError):
        load_table(bad)

    bad_json = tmp_path / "bad.json"
    bad_json.write_text("{not json", encoding="utf-8")
    with pytest.raises(DataError):
        load_table(bad_json)

    bad_line = tmp_path / "bad.jsonl"
    bad_line.write_text('{"a": 1}\n[1, 2]\n', encoding="utf-8")
    with pytest.raises(DataError):
        load_table(bad_line)


def test_resolve_column_exact_ci_auto_and_errors(tmp_path):
    path = tmp_path / "scores.csv"
    path.write_text("Target_ID,DockQ,format\nA,0.5,Fab\n", encoding="utf-8")
    table = load_table(path)
    assert resolve_column(table, "Target_ID", "target ID", ("target_id", "id"), "id-col") == "Target_ID"
    assert resolve_column(table, "target_id", "target ID", ("target_id", "id"), "id-col") == "Target_ID"
    assert resolve_column(table, None, "target ID", ("target_id", "id"), "id-col") == "Target_ID"
    assert resolve_column(table, None, "score", ("dockq", "score"), "score-col") == "DockQ"
    with pytest.raises(DataError, match="not found"):
        resolve_column(table, "nope", "score", ("dockq",), "score-col")
    with pytest.raises(DataError, match="could not auto-detect"):
        resolve_column(table, None, "score", ("missing_a", "missing_b"), "score-col")
