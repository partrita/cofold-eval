from __future__ import annotations

import xml.etree.ElementTree as ET

from cofold_eval.analysis import compare_files
from cofold_eval.report import render_markdown, verdict
from cofold_eval.svg import render_report_svg

TABLE_A = """target_id,format,cdr_h3_len,DockQ
T1,Fab,10,0.60
T2,Fab,12,0.70
T3,VHH,15,0.50
T4,VHH,20,0.40
T5,Fab,9,0.30
"""

TABLE_B = """target_id,format,cdr_h3_len,DockQ
T1,Fab,10,0.50
T2,Fab,12,0.65
T3,VHH,15,0.55
T4,VHH,20,0.45
T5,Fab,9,0.30
"""


def _result(tmp_path, label_a="Model <A> & friends", label_b="Model B"):
    a = tmp_path / "a.csv"
    b = tmp_path / "b.csv"
    a.write_text(TABLE_A, encoding="utf-8")
    b.write_text(TABLE_B, encoding="utf-8")
    return compare_files(
        a,
        b,
        label_a=label_a,
        label_b=label_b,
        group_cols=["format"],
        cdr_col="cdr_h3_len",
        n_boot=300,
        seed=42,
    )


def test_svg_is_well_formed_and_contains_report_parts(tmp_path):
    result = _result(tmp_path)
    svg = render_report_svg(result)
    root = ET.fromstring(svg)
    assert root.tag.endswith("svg")
    assert root.attrib["width"] == "1080"
    assert int(root.attrib["height"]) > 600

    assert "cofold-eval" in svg
    assert "Paired difference (A − B) with 95% bootstrap CI" in svg
    assert "Mean DockQ by group" in svg
    assert "Threshold success rates by group" in svg
    assert "Overall (paired)" in svg
    assert "Fab" in svg and "VHH" in svg
    assert "≤11" in svg and "12–16" in svg and "≥17" in svg
    assert "Acceptable 0.23" in svg and "Medium 0.49" in svg and "High 0.80" in svg
    assert "github.com/partrita/cofold-eval" in svg
    # no scripts or styles are embedded
    assert "<script" not in svg
    assert "<style" not in svg


def test_svg_escapes_user_labels(tmp_path):
    result = _result(tmp_path)
    svg = render_report_svg(result)
    assert "Model &lt;A&gt; &amp; friends" in svg
    assert "Model <A> & friends" not in svg
    ET.fromstring(svg)


def test_svg_handles_single_target_group(tmp_path):
    a = tmp_path / "a.csv"
    b = tmp_path / "b.csv"
    a.write_text("target_id,format,DockQ\nT1,Solo,0.5\nT2,Duo,0.6\nT3,Duo,0.7\n", encoding="utf-8")
    b.write_text("target_id,format,DockQ\nT1,Solo,0.55\nT2,Duo,0.62\nT3,Duo,0.65\n", encoding="utf-8")
    result = compare_files(a, b, group_cols=["format"], n_boot=200, seed=1)
    svg = render_report_svg(result)
    ET.fromstring(svg)
    assert "n/a" in svg
    assert "Solo" in svg


def test_markdown_and_verdict(tmp_path):
    result = _result(tmp_path)
    md = render_markdown(result)
    assert md.startswith("## cofold-eval")
    assert "### Model summary" in md
    assert "### Paired difference" in md
    assert "### Breakdown by `format`" in md
    assert "### Breakdown by CDR-H3 length (`cdr_h3_len`)" in md
    assert "**Verdict:**" in md
    assert "Model B" in verdict(result)

    md_with_svg = render_markdown(result, svg_path="examples/report.svg")
    assert "![cofold-eval report](examples/report.svg)" in md_with_svg


def test_verdict_reports_no_significant_difference_when_identical(tmp_path):
    a = tmp_path / "a.csv"
    b = tmp_path / "b.csv"
    text = "target_id,DockQ\nT1,0.5\nT2,0.6\nT3,0.7\n"
    a.write_text(text, encoding="utf-8")
    b.write_text(text, encoding="utf-8")
    result = compare_files(a, b, n_boot=200, seed=1)
    assert result["summary"]["difference"]["significant"] is False
    assert "No statistically significant difference" in verdict(result)
