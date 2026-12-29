"""Dependency-free SVG report: forest plot, grouped DockQ bars and a rate table.

Everything is drawn with plain SVG primitives and presentation attributes
(no <style> block, no external fonts or scripts) so the file renders the same
in browsers, VS Code, terminal viewers and GitHub READMEs.
"""

from __future__ import annotations

import html
from typing import Any

from .report import fmt_num, fmt_p, fmt_pct

FONT_SANS = "Inter, Segoe UI, system-ui, -apple-system, Helvetica Neue, Arial, sans-serif"
FONT_MONO = "ui-monospace, SFMono-Regular, Menlo, Consolas, Liberation Mono, monospace"

W = 1080
PAD = 36
CONTENT_W = W - 2 * PAD

INK = "#0f172a"
MUTED = "#64748b"
FAINT = "#94a3b8"
LINE = "#e2e8f0"
PANEL = "#f8fafc"
COLOR_A = "#2563eb"
COLOR_B = "#f97316"
SIG = "#059669"
SIG_BG = "#d1fae5"
SIG_TEXT = "#065f46"
NEUTRAL = "#94a3b8"
NEUTRAL_BG = "#e2e8f0"
NEUTRAL_TEXT = "#475569"

THRESHOLD_STYLES = (
    ("acceptable", 0.23, "#f59e0b", "Acceptable"),
    ("medium", 0.49, "#3b82f6", "Medium"),
    ("high", 0.80, "#10b981", "High"),
)


def _esc(value: Any) -> str:
    return html.escape(str(value), quote=True)


def _truncate(text: str, limit: int) -> str:
    if len(text) <= limit:
        return text
    return text[: limit - 1] + "…"


def _text(
    x: float,
    y: float,
    content: Any,
    *,
    size: float = 12,
    fill: str = INK,
    weight: str = "400",
    anchor: str = "start",
    family: str = FONT_SANS,
    extra: str = "",
) -> str:
    parts = [
        f'x="{x:.1f}"',
        f'y="{y:.1f}"',
        f'font-family="{_esc(family)}"',
        f'font-size="{size}"',
        f'font-weight="{weight}"',
        f'fill="{fill}"',
    ]
    if anchor != "start":
        parts.append(f'text-anchor="{anchor}"')
    if extra:
        parts.append(extra)
    return f"<text {' '.join(parts)}>{_esc(content)}</text>"


def _rect(
    x: float,
    y: float,
    w: float,
    h: float,
    *,
    fill: str = "none",
    stroke: str = "none",
    stroke_width: float = 1,
    rx: float = 0,
    extra: str = "",
) -> str:
    parts = [
        f'x="{x:.1f}"',
        f'y="{y:.1f}"',
        f'width="{max(w, 0.0):.1f}"',
        f'height="{max(h, 0.0):.1f}"',
        f'fill="{fill}"',
        f'stroke="{stroke}"',
        f'stroke-width="{stroke_width}"',
    ]
    if rx:
        parts.append(f'rx="{rx}"')
    if extra:
        parts.append(extra)
    return f"<rect {' '.join(parts)}/>"


def _line(
    x1: float,
    y1: float,
    x2: float,
    y2: float,
    *,
    stroke: str = LINE,
    width: float = 1,
    dash: str | None = None,
    cap: str | None = None,
) -> str:
    parts = [
        f'x1="{x1:.1f}"',
        f'y1="{y1:.1f}"',
        f'x2="{x2:.1f}"',
        f'y2="{y2:.1f}"',
        f'stroke="{stroke}"',
        f'stroke-width="{width}"',
    ]
    if dash:
        parts.append(f'stroke-dasharray="{dash}"')
    if cap:
        parts.append(f'stroke-linecap="{cap}"')
    return f"<line {' '.join(parts)}/>"


def _circle(
    cx: float, cy: float, r: float, *, fill: str, stroke: str = "none", stroke_width: float = 0
) -> str:
    return (
        f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r}" fill="{fill}" '
        f'stroke="{stroke}" stroke-width="{stroke_width}"/>'
    )


def _delta(value: float | None, digits: int = 3) -> str:
    return fmt_num(value, digits, unicode_minus=True)


def _ci_text(low: float | None, high: float | None, digits: int = 3) -> str:
    if low is None or high is None:
        return "n/a"
    return f"[{_delta(low, digits)}, {_delta(high, digits)}]"


def _si(p: float | None) -> str:
    text = fmt_p(p).replace("<", "< ").replace(">", "> ")
    return text


def render_report_svg(result: dict[str, Any]) -> str:
    """Build a standalone SVG document from a :func:`compare_files` result."""
    summary = result["summary"]
    diff = summary["difference"]
    label_a = result["models"]["a"]["label"]
    label_b = result["models"]["b"]["label"]
    targets = result["targets"]
    params = result["parameters"]
    n = targets["paired"]
    alpha = params["alpha"]

    body: list[str] = []
    y = 0.0

    # ---------------------------------------------------------------- header
    y = 54
    body.append(_text(PAD, y, "cofold-eval · paired benchmark report", size=25, weight="700"))
    y += 24
    subtitle = (
        f"{_truncate(label_a, 40)} vs {_truncate(label_b, 40)}   ·   "
        f"n = {n} paired targets   ·   {params['n_boot']:,} bootstrap resamples   ·   "
        f"seed {params['seed']}   ·   α = {alpha}"
    )
    body.append(_text(PAD, y, subtitle, size=12.5, fill=MUTED))

    # ----------------------------------------------------------------- cards
    y = 96
    card_h = 84
    gap = 16
    card_w = (CONTENT_W - 3 * gap) / 4
    stats_a = summary["model_a"]
    stats_b = summary["model_b"]
    significant = bool(diff.get("significant"))

    cards = [
        {
            "label": f"{_truncate(label_a, 24)} · mean DockQ",
            "value": fmt_num(stats_a["mean"], 3),
            "sub": f"median {fmt_num(stats_a['median'], 3)} · SD {fmt_num(stats_a['std'], 3)} · n {stats_a['n']}",
            "value_fill": INK,
        },
        {
            "label": f"{_truncate(label_b, 24)} · mean DockQ",
            "value": fmt_num(stats_b["mean"], 3),
            "sub": f"median {fmt_num(stats_b['median'], 3)} · SD {fmt_num(stats_b['std'], 3)} · n {stats_b['n']}",
            "value_fill": INK,
        },
        {
            "label": "Δ mean (A − B)",
            "value": _delta(diff["mean"], 4),
            "sub": f"95% CI {_ci_text(diff['ci_low'], diff['ci_high'], 4)}",
            "value_fill": SIG if significant else INK,
        },
        {
            "label": "Bootstrap p (two-sided)",
            "value": _si(diff["p_value"]),
            "sub": None,
            "value_fill": SIG if significant else INK,
        },
    ]
    for idx, card in enumerate(cards):
        cx = PAD + idx * (card_w + gap)
        body.append(_rect(cx, y, card_w, card_h, fill=PANEL, stroke=LINE, stroke_width=1, rx=10))
        body.append(_text(cx + 16, y + 24, card["label"], size=11.5, fill=MUTED, weight="500"))
        value_font = 22 if len(str(card["value"])) <= 8 else 19
        body.append(
            _text(cx + 16, y + 56, card["value"], size=value_font, weight="700", fill=card["value_fill"])
        )
        if card["sub"] is not None:
            body.append(_text(cx + 16, y + 73, card["sub"], size=10.5, fill=MUTED, family=FONT_MONO))
        else:
            pill_text = ("significant" if significant else "not significant") + f" · α = {alpha}"
            pill_w = len(pill_text) * 5.9 + 20
            body.append(
                _rect(
                    cx + 16,
                    y + 60,
                    pill_w,
                    19,
                    fill=SIG_BG if significant else NEUTRAL_BG,
                    rx=9.5,
                )
            )
            body.append(
                _text(
                    cx + 16 + pill_w / 2,
                    y + 73,
                    pill_text,
                    size=10.5,
                    weight="600",
                    fill=SIG_TEXT if significant else NEUTRAL_TEXT,
                    anchor="middle",
                )
            )
    y += card_h

    # ------------------------------------------------------- rows to display
    rows: list[dict[str, Any]] = []
    overall_row = {
        "kind": "row",
        "label": "Overall (paired)",
        "n": n,
        "model_a": stats_a,
        "model_b": stats_b,
        "difference": diff,
        "bold": True,
        "bar_label": "Overall",
    }
    rows.append(overall_row)
    for bd in result["breakdowns"]:
        if bd["kind"] == "group":
            section_label = f"By {bd['column']}"
        else:
            section_label = f"By CDR-H3 length ({bd['column']})"
        rows.append({"kind": "section", "label": section_label})
        for group in bd["groups"]:
            rows.append(
                {
                    "kind": "row",
                    "label": group["label"],
                    "n": group["n"],
                    "model_a": group["model_a"],
                    "model_b": group["model_b"],
                    "difference": group["difference"],
                    "bold": False,
                    "bar_label": group["label"],
                }
            )

    # ----------------------------------------------------------- forest plot
    y += 36
    body.append(_text(PAD, y, "Paired difference (A − B) with 95% bootstrap CI", size=15.5, weight="700"))
    y += 20
    body.append(
        _text(
            PAD,
            y,
            f"Negative Δ ⇒ {_truncate(label_b, 28)} scores higher. "
            f"Green = CI excludes 0 (significant at α = {alpha}); grey = CI spans 0.",
            size=11.5,
            fill=MUTED,
        )
    )
    y += 26

    plot_x0 = 330.0
    plot_x1 = 752.0
    mid = (plot_x0 + plot_x1) / 2.0
    half = (plot_x1 - plot_x0) / 2.0
    n_x = 296.0
    num_x = 772.0
    p_x = float(W - PAD)

    header_y = y
    body.append(_text(PAD + 8, header_y, "Group", size=10.5, weight="600", fill=MUTED))
    body.append(_text(n_x, header_y, "n", size=10.5, weight="600", fill=MUTED, anchor="end"))
    body.append(_text(plot_x0, header_y, f"← {_truncate(label_b, 20)} better", size=10, fill=MUTED))
    body.append(
        _text(plot_x1, header_y, f"{_truncate(label_a, 20)} better →", size=10, fill=MUTED, anchor="end")
    )
    body.append(_text(num_x, header_y, "Δ [95% CI]", size=10.5, weight="600", fill=MUTED))
    body.append(_text(p_x, header_y, "p", size=10.5, weight="600", fill=MUTED, anchor="end"))
    y += 8
    body.append(_line(PAD, y, W - PAD, y, stroke=LINE, width=1))
    y += 6

    abs_values: list[float] = [0.01]
    for row in rows:
        if row["kind"] != "row":
            continue
        d = row["difference"]
        if d.get("ci_low") is not None:
            abs_values.extend([abs(d["ci_low"]), abs(d["ci_high"]), abs(d["mean"])])
        elif d.get("mean") is not None:
            abs_values.append(abs(d["mean"]))
    lim = max(abs_values) * 1.12

    def x_of(value: float) -> float:
        return mid + (value / lim) * half

    forest_top = y
    row_h = 27.0
    section_h = 29.0

    # vertical guide lines first (drawn underneath the rows)
    guide_bottom_placeholder = len(body)
    body.append("")  # filled once the forest bottom is known
    for frac in (-1.0, -0.5, 0.0, 0.5, 1.0):
        gx = mid + frac * half
        if frac == 0.0:
            body.append(_line(gx, forest_top, gx, forest_top + 1, stroke=FAINT, width=1.2, dash="3 4"))
        else:
            body.append(_line(gx, forest_top, gx, forest_top + 1, stroke=LINE, width=1))

    for row in rows:
        if row["kind"] == "section":
            base = y + 19
            body.append(
                _text(
                    PAD + 8,
                    base,
                    row["label"].upper(),
                    size=10.5,
                    weight="700",
                    fill=MUTED,
                    extra='letter-spacing="0.06em"',
                )
            )
            body.append(_line(PAD, y + section_h - 3, W - PAD, y + section_h - 3, stroke=LINE, width=1))
            y += section_h
            continue

        base = y + 18
        cy = y + 13.5
        d = row["difference"]
        bold = row.get("bold", False)
        label_weight = "700" if bold else "400"
        body.append(_text(PAD + 8, base, _truncate(str(row["label"]), 32), size=12, weight=label_weight))
        body.append(_text(n_x, base, str(row["n"]), size=11.5, fill=MUTED, anchor="end", family=FONT_MONO))

        if d.get("ci_low") is not None and d.get("ci_high") is not None:
            color = SIG if d.get("significant") else NEUTRAL
            x_lo = x_of(d["ci_low"])
            x_hi = x_of(d["ci_high"])
            body.append(_line(x_lo, cy, x_hi, cy, stroke=color, width=2.6, cap="round"))
            for edge in (x_lo, x_hi):
                body.append(_line(edge, cy - 4.5, edge, cy + 4.5, stroke=color, width=2))
            body.append(_circle(x_of(d["mean"]), cy, 5.0, fill=color, stroke="#ffffff", stroke_width=1.5))
            num_text = f"{_delta(d['mean'], 3)} {_ci_text(d['ci_low'], d['ci_high'], 3)}"
        else:
            if d.get("mean") is not None:
                body.append(
                    _circle(x_of(d["mean"]), cy, 4.0, fill=NEUTRAL, stroke="#ffffff", stroke_width=1.2)
                )
            num_text = f"{_delta(d.get('mean'), 3)} n/a"
        body.append(
            _text(num_x, base, num_text, size=11, fill=INK, family=FONT_MONO, weight="600" if bold else "400")
        )
        body.append(
            _text(
                p_x,
                base,
                "p " + _si(d.get("p_value")) if d.get("p_value") is not None else "p n/a",
                size=11,
                fill=INK if d.get("significant") else MUTED,
                anchor="end",
                family=FONT_MONO,
            )
        )
        y += row_h

    forest_bottom = y
    # replace the placeholder with the real guide lines
    guides: list[str] = []
    for frac in (-1.0, -0.5, 0.0, 0.5, 1.0):
        gx = mid + frac * half
        if frac == 0.0:
            guides.append(_line(gx, forest_top, gx, forest_bottom, stroke=FAINT, width=1.2, dash="3 4"))
        else:
            guides.append(_line(gx, forest_top, gx, forest_bottom, stroke=LINE, width=1))
    # remove the 5 placeholder guide lines that were appended right after the placeholder
    # (placeholder at index guide_bottom_placeholder, then 5 guide strings)
    body[guide_bottom_placeholder : guide_bottom_placeholder + 6] = guides

    # axis
    y += 6
    axis_y = y
    body.append(_line(plot_x0, axis_y, plot_x1, axis_y, stroke="#cbd5e1", width=1))
    for frac, tick in ((-1.0, -lim), (-0.5, -lim / 2), (0.0, 0.0), (0.5, lim / 2), (1.0, lim)):
        gx = mid + frac * half
        body.append(_line(gx, axis_y, gx, axis_y + 4, stroke="#cbd5e1", width=1))
        tick_label = "0" if tick == 0 else _delta(tick, 3)
        body.append(
            _text(gx, axis_y + 17, tick_label, size=10, fill=MUTED, anchor="middle", family=FONT_MONO)
        )
    body.append(_text(mid, axis_y + 32, "Δ DockQ (A − B)", size=10.5, fill=MUTED, anchor="middle"))
    y = axis_y + 44

    # ---------------------------------------------------------- grouped bars
    y += 18
    body.append(_text(PAD, y, "Mean DockQ by group", size=15.5, weight="700"))
    y += 19
    body.append(
        _text(
            PAD,
            y,
            "Paired targets only. Dashed lines mark the DockQ quality thresholds "
            "(Acceptable ≥ 0.23 · Medium ≥ 0.49 · High ≥ 0.80).",
            size=11.5,
            fill=MUTED,
        )
    )
    # legend (top-right): draw B first from the right edge, then A to its left
    legend_y = y - 32
    legend_b = _truncate(label_b, 20)
    legend_a = _truncate(label_a, 20)
    lx = float(W - PAD)
    for label, color in ((legend_b, COLOR_B), (legend_a, COLOR_A)):
        tw = len(label) * 6.8
        body.append(_text(lx, legend_y + 9.5, label, size=11, fill=INK, anchor="end", weight="500"))
        sx = lx - tw - 8
        body.append(_rect(sx, legend_y, 11, 11, fill=color, rx=2.5))
        lx = sx - 22

    chart_top = y + 20
    chart_h = 196.0
    chart_bottom = chart_top + chart_h
    chart_x0 = 72.0
    chart_x1 = 964.0

    def y_of_score(score: float) -> float:
        clamped = max(0.0, min(1.0, score))
        return chart_bottom - clamped * chart_h

    # y grid + labels
    for step in range(0, 6):
        value = step * 0.2
        gy = y_of_score(value)
        body.append(_line(chart_x0, gy, chart_x1, gy, stroke=LINE if step else "#cbd5e1", width=1))
        body.append(
            _text(chart_x0 - 10, gy + 4, f"{value:.1f}", size=10, fill=MUTED, anchor="end", family=FONT_MONO)
        )

    # threshold lines
    for _key, value, color, name in THRESHOLD_STYLES:
        ty = y_of_score(value)
        body.append(_line(chart_x0, ty, chart_x1, ty, stroke=color, width=1.3, dash="5 4"))
        body.append(_text(chart_x1 + 8, ty + 3.5, f"{name} {value:.2f}", size=10, fill=color, weight="600"))

    bar_rows = [row for row in rows if row["kind"] == "row"]
    count = max(1, len(bar_rows))
    slot = (chart_x1 - chart_x0) / count
    bar_w = min(36.0, slot * 0.26)
    pair_gap = 6.0

    for idx, row in enumerate(bar_rows):
        center = chart_x0 + slot * (idx + 0.5)
        mean_a = row["model_a"]["mean"] or 0.0
        mean_b = row["model_b"]["mean"] or 0.0
        for offset, value, color, present in (
            (-(pair_gap / 2 + bar_w), mean_a, COLOR_A, row["model_a"]["mean"] is not None),
            (pair_gap / 2, mean_b, COLOR_B, row["model_b"]["mean"] is not None),
        ):
            bx = center + offset
            top = y_of_score(value)
            body.append(
                _rect(
                    bx,
                    top,
                    bar_w,
                    chart_bottom - top,
                    fill=color,
                    rx=3,
                    extra=f'fill-opacity="{0.92 if present else 0.3}"',
                )
            )
            label_text = f"{value:.3f}"
            label_w = len(label_text) * 5.4 + 6
            body.append(
                _rect(
                    bx + bar_w / 2 - label_w / 2,
                    top - 14.5,
                    label_w,
                    12,
                    fill="#ffffff",
                    rx=2,
                    extra='fill-opacity="0.88"',
                )
            )
            body.append(
                _text(
                    bx + bar_w / 2,
                    top - 5,
                    label_text,
                    size=9.5,
                    fill=MUTED,
                    anchor="middle",
                    family=FONT_MONO,
                )
            )
        body.append(
            _text(
                center,
                chart_bottom + 18,
                _truncate(str(row["bar_label"]), 16),
                size=11.5,
                fill=INK,
                anchor="middle",
                weight="600" if row.get("bold") else "400",
            )
        )
    y = chart_bottom + 38

    # ----------------------------------------------------------- rate table
    y += 14
    body.append(_text(PAD, y, "Threshold success rates by group", size=15.5, weight="700"))
    y += 18
    body.append(
        _text(
            PAD,
            y,
            f"A = {_truncate(label_a, 30)} · B = {_truncate(label_b, 30)} · rates are the share of paired targets at or above each DockQ threshold.",
            size=11.5,
            fill=MUTED,
        )
    )
    y += 16

    col_group = PAD + 8
    cols = [
        ("n", 262.0),
        ("A mean", 342.0),
        ("A ≥0.23", 418.0),
        ("A ≥0.49", 488.0),
        ("A ≥0.80", 558.0),
        ("B mean", 646.0),
        ("B ≥0.23", 722.0),
        ("B ≥0.49", 792.0),
        ("B ≥0.80", 862.0),
    ]
    head_base = y + 16
    body.append(_text(col_group, head_base, "Group", size=10.5, weight="600", fill=MUTED))
    for name, cx in cols:
        body.append(
            _text(cx, head_base, name, size=10.5, weight="600", fill=MUTED, anchor="end", family=FONT_MONO)
        )
    y += 24
    body.append(_line(PAD, y, W - PAD, y, stroke="#cbd5e1", width=1))
    table_row_h = 22.0
    stripe_idx = 0

    def append_table_row(row: dict[str, Any], *, bold: bool, stripe: bool) -> None:
        nonlocal y, stripe_idx
        base = y + 15.5
        if stripe:
            body.append(_rect(PAD, y + 1, CONTENT_W, table_row_h - 2, fill=PANEL, rx=3))
        weight = "700" if bold else "400"
        body.append(_text(col_group, base, _truncate(str(row["label"]), 30), size=11.5, weight=weight))
        a = row["model_a"]
        b = row["model_b"]
        values = [
            str(row["n"]),
            fmt_num(a["mean"], 4),
            fmt_pct(a["acceptable_rate"]),
            fmt_pct(a["medium_rate"]),
            fmt_pct(a["high_rate"]),
            fmt_num(b["mean"], 4),
            fmt_pct(b["acceptable_rate"]),
            fmt_pct(b["medium_rate"]),
            fmt_pct(b["high_rate"]),
        ]
        for (name, cx), value in zip(cols, values, strict=True):
            body.append(
                _text(
                    cx,
                    base,
                    value,
                    size=11,
                    fill=INK if name.endswith("mean") or name == "n" else MUTED,
                    anchor="end",
                    family=FONT_MONO,
                    weight=weight,
                )
            )
        y += table_row_h
        stripe_idx += 1

    append_table_row(overall_row, bold=True, stripe=False)
    for row in rows:
        if row is overall_row:
            continue
        if row["kind"] == "section":
            y += 6
            body.append(
                _text(
                    col_group,
                    y + 14,
                    row["label"].upper(),
                    size=10,
                    weight="700",
                    fill=MUTED,
                    extra='letter-spacing="0.06em"',
                )
            )
            y += 20
            stripe_idx = 0
        else:
            append_table_row(row, bold=False, stripe=stripe_idx % 2 == 1)

    # ---------------------------------------------------------------- footer
    y += 16
    body.append(_line(PAD, y, W - PAD, y, stroke=LINE, width=1))
    y += 17
    footer = (
        f"Generated by cofold-eval v{result.get('version', '')} · github.com/partrita/cofold-eval · "
        f"Δ = A − B · DockQ thresholds: Acceptable ≥ 0.23 · Medium ≥ 0.49 · High ≥ 0.80"
    )
    body.append(_text(PAD, y, footer, size=10, fill=FAINT))
    height = int(round(y + 26))

    defs = (
        "<defs>"
        '<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">'
        '<stop offset="0%" stop-color="#ffffff"/>'
        '<stop offset="100%" stop-color="#fbfdff"/>'
        "</linearGradient>"
        "</defs>"
    )
    header = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{height}" '
        f'viewBox="0 0 {W} {height}" role="img" aria-label="cofold-eval benchmark report">'
    )
    background = _rect(0, 0, W, height, fill="url(#bg)")
    return "\n".join([header, defs, background, *body, "</svg>"]) + "\n"
