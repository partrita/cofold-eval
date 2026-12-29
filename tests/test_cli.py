from __future__ import annotations

import json
import os
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src"
EXAMPLES = ROOT / "examples"
EXAMPLE_A = EXAMPLES / "OFold-High.csv"
EXAMPLE_B = EXAMPLES / "OpenDDE-v2.csv"


def _run(*args: str) -> subprocess.CompletedProcess[str]:
    env = dict(os.environ)
    env["PYTHONPATH"] = str(SRC) + os.pathsep + env.get("PYTHONPATH", "")
    return subprocess.run(
        [sys.executable, "-m", "cofold_eval", *args],
        capture_output=True,
        text=True,
        env=env,
        cwd=str(ROOT),
        timeout=120,
    )


def test_version_and_help():
    version = _run("--version")
    assert version.returncode == 0
    assert "cofold-eval 0.1.0" in version.stdout
    help_res = _run()
    assert help_res.returncode == 0
    assert "compare" in help_res.stdout


def test_compare_examples_markdown_output():
    res = _run(
        "compare",
        str(EXAMPLE_A),
        str(EXAMPLE_B),
        "--group-by",
        "format",
        "--cdr-col",
        "cdr_h3_len",
        "--n-boot",
        "500",
    )
    assert res.returncode == 0, res.stderr
    out = res.stdout
    assert "## cofold-eval — paired benchmark report" in out
    assert "| Paired targets | 117 |" in out
    assert "| Only in A (5) |" in out
    assert "| Only in B (2) |" in out
    assert "Duplicate IDs | A: 0 · B: 1" in out
    assert "### Breakdown by `format`" in out
    assert "### Breakdown by CDR-H3 length (`cdr_h3_len`)" in out
    assert "**Verdict:** **OpenDDE-v2** is significantly better than OFold-High" in out


def test_compare_json_stdout_is_machine_readable():
    res = _run("compare", str(EXAMPLE_A), str(EXAMPLE_B), "--n-boot", "300", "--seed", "7", "--json")
    assert res.returncode == 0, res.stderr
    payload = json.loads(res.stdout)
    assert payload["tool"] == "cofold-eval"
    assert payload["parameters"]["seed"] == 7
    assert payload["targets"]["paired"] == 117
    diff = payload["summary"]["difference"]
    assert diff["definition"] == "model_a - model_b"
    assert diff["ci_low"] <= diff["mean"] <= diff["ci_high"]
    assert payload["models"]["a"]["label"] == "OFold-High"


def test_compare_writes_svg_json_markdown_and_quiet(tmp_path):
    svg = tmp_path / "out" / "report.svg"
    js = tmp_path / "out" / "report.json"
    md = tmp_path / "out" / "report.md"
    res = _run(
        "compare",
        str(EXAMPLE_A),
        str(EXAMPLE_B),
        "--n-boot",
        "300",
        "--svg",
        str(svg),
        "--json-out",
        str(js),
        "--markdown-out",
        str(md),
        "--quiet",
    )
    assert res.returncode == 0, res.stderr
    assert res.stdout == ""
    assert svg.exists() and js.exists() and md.exists()

    root = ET.parse(svg).getroot()
    assert root.tag.endswith("svg")
    text = svg.read_text(encoding="utf-8")
    assert "OFold-High" in text and "OpenDDE-v2" in text
    assert json.loads(js.read_text(encoding="utf-8"))["targets"]["paired"] == 117
    assert md.read_text(encoding="utf-8").startswith("## cofold-eval")


def test_examples_report_svg_is_committed_and_valid():
    svg_path = EXAMPLES / "report.svg"
    assert svg_path.exists()
    ET.parse(svg_path)
    content = svg_path.read_text(encoding="utf-8")
    assert "OFold-High" in content and "OpenDDE-v2" in content


def test_missing_file_exits_2(tmp_path):
    res = _run("compare", str(tmp_path / "nope.csv"), str(EXAMPLE_B))
    assert res.returncode == 2
    assert "error" in res.stderr.lower()


def test_missing_id_column_exits_2():
    res = _run("compare", str(EXAMPLE_A), str(EXAMPLE_B), "--id-col", "nope", "--n-boot", "50")
    assert res.returncode == 2
    assert "not found" in res.stderr


def test_unknown_group_column_exits_2():
    res = _run("compare", str(EXAMPLE_A), str(EXAMPLE_B), "--group-by", "nope", "--n-boot", "50")
    assert res.returncode == 2
    assert "nope" in res.stderr


def test_invalid_arguments_exit_2():
    assert _run("compare", str(EXAMPLE_A), str(EXAMPLE_B), "--n-boot", "0").returncode == 2
    assert _run("compare", str(EXAMPLE_A), str(EXAMPLE_B), "--cdr-bins", "abc").returncode == 2
    assert _run("compare", str(EXAMPLE_A), str(EXAMPLE_B), "--alpha", "1.5", "--n-boot", "50").returncode == 2


def test_too_few_pairs_exits_2(tmp_path):
    a = tmp_path / "a.csv"
    b = tmp_path / "b.csv"
    a.write_text("target_id,DockQ\nT1,0.5\nT2,0.6\n", encoding="utf-8")
    b.write_text("target_id,DockQ\nT1,0.55\nT9,0.61\n", encoding="utf-8")
    res = _run("compare", str(a), str(b))
    assert res.returncode == 2
    assert "at least 2 paired targets" in res.stderr


@pytest.mark.parametrize("filename", ["examples/report.json", "examples/report.md"])
def test_committed_example_artifacts_exist(filename):
    assert (ROOT / filename).exists()
