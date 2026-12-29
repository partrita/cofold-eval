"""Human-readable renderers (Markdown tables, verdicts) for cofold-eval results."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any

MINUS = "\u2212"


def fmt_num(value: float | None, digits: int = 3, unicode_minus: bool = False) -> str:
    """Format a float (or None) with fixed decimals."""
    if value is None:
        return "n/a"
    text = f"{value:.{digits}f}"
    if text.startswith("-"):
        if float(text) == 0.0:
            text = text[1:]
        elif unicode_minus:
            text = MINUS + text[1:]
    return text


def fmt_int(value: float | None) -> str:
    if value is None:
        return "n/a"
    return f"{value:,.0f}"


def fmt_p(p: float | None) -> str:
    """Format a p-value compactly."""
    if p is None:
        return "n/a"
    if p < 1e-4:
        return "<0.0001"
    if p > 0.999:
        return ">0.999"
    if p >= 0.001:
        return f"{p:.4f}"
    return f"{p:.5f}"


def fmt_p_eq(p: float | None) -> str:
    """Format a p-value for use after ``p`` / ``bootstrap p``."""
    if p is None:
        return "= n/a"
    if p < 1e-4:
        return "< 0.0001"
    if p > 0.999:
        return "> 0.999"
    if p >= 0.001:
        return f"= {p:.4f}"
    return f"= {p:.5f}"


def fmt_pct(rate: float | None, digits: int = 1) -> str:
    if rate is None:
        return "n/a"
    return f"{rate * 100:.{digits}f}%"


def fmt_ci(lo: float | None, hi: float | None, digits: int = 3) -> str:
    if lo is None or hi is None:
        return "n/a"
    return f"[{fmt_num(lo, digits)}, {fmt_num(hi, digits)}]"


def _sample_ids(ids: Sequence[str], limit: int = 10) -> str:
    if not ids:
        return "-"
    shown = ", ".join(ids[:limit])
    if len(ids) > limit:
        shown += f", … (+{len(ids) - limit} more)"
    return shown


def verdict(result: dict[str, Any]) -> str:
    """One-sentence statistical verdict for the overall paired comparison."""
    summary = result["summary"]
    diff = summary["difference"]
    label_a = result["models"]["a"]["label"]
    label_b = result["models"]["b"]["label"]
    alpha = result["parameters"]["alpha"]
    if diff["n"] < 2 or diff["p_value"] is None:
        return "Not enough paired targets for a statistical test (n < 2)."
    p_text = fmt_p_eq(diff["p_value"])
    delta = fmt_num(diff["mean"], 4)
    ci = fmt_ci(diff["ci_low"], diff["ci_high"], 4)
    if diff["significant"]:
        if diff["mean"] < 0:
            winner = f"**{label_b}** is significantly better than {label_a}"
        elif diff["mean"] > 0:
            winner = f"**{label_a}** is significantly better than {label_b}"
        else:
            winner = "Difference is significant"
        return (
            f"{winner} on paired targets: Δ = {delta} (95% CI {ci}, "
            f"bootstrap p {p_text}; α = {alpha}). "
            f"Δ is defined as {label_a} − {label_b}."
        )
    return (
        f"No statistically significant difference between {label_a} and {label_b} "
        f"at α = {alpha}: Δ = {delta} (95% CI {ci}, bootstrap p {p_text}). "
        f"Δ is defined as {label_a} − {label_b}."
    )


def _summary_table_rows(result: dict[str, Any]) -> list[str]:
    summary = result["summary"]
    label_a = result["models"]["a"]["label"]
    label_b = result["models"]["b"]["label"]
    lines = [
        "| Model | n | Mean DockQ | Median | SD | Min | Max | ≥0.23 Acceptable | ≥0.49 Medium | ≥0.80 High |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for label, key in ((label_a, "model_a"), (label_b, "model_b")):
        stats = summary[key]
        lines.append(
            "| "
            + " | ".join(
                [
                    label,
                    str(stats["n"]),
                    fmt_num(stats["mean"], 4),
                    fmt_num(stats["median"], 4),
                    fmt_num(stats["std"], 4),
                    fmt_num(stats["min"], 3),
                    fmt_num(stats["max"], 3),
                    fmt_pct(stats["acceptable_rate"]),
                    fmt_pct(stats["medium_rate"]),
                    fmt_pct(stats["high_rate"]),
                ]
            )
            + " |"
        )
    return lines


def _breakdown_table(result: dict[str, Any], breakdown: dict[str, Any]) -> list[str]:
    label_a = result["models"]["a"]["label"]
    label_b = result["models"]["b"]["label"]
    lines = [
        f"| Group | n | {label_a} mean | {label_b} mean | Δ (A − B) | 95% CI | p | "
        f"A ≥0.23 | B ≥0.23 | A ≥0.49 | B ≥0.49 | A ≥0.80 | B ≥0.80 |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for group in breakdown["groups"]:
        diff = group["difference"]
        sa = group["model_a"]
        sb = group["model_b"]
        lines.append(
            "| "
            + " | ".join(
                [
                    str(group["label"]),
                    str(group["n"]),
                    fmt_num(sa["mean"], 4),
                    fmt_num(sb["mean"], 4),
                    fmt_num(diff["mean"], 4),
                    fmt_ci(diff["ci_low"], diff["ci_high"], 4),
                    fmt_p(diff["p_value"]),
                    fmt_pct(sa["acceptable_rate"]),
                    fmt_pct(sb["acceptable_rate"]),
                    fmt_pct(sa["medium_rate"]),
                    fmt_pct(sb["medium_rate"]),
                    fmt_pct(sa["high_rate"]),
                    fmt_pct(sb["high_rate"]),
                ]
            )
            + " |"
        )
    return lines


def render_markdown(result: dict[str, Any], svg_path: str | None = None) -> str:
    """Render the full comparison as a Markdown report (terminal- and PR-friendly)."""
    models = result["models"]
    label_a = models["a"]["label"]
    label_b = models["b"]["label"]
    targets = result["targets"]
    params = result["parameters"]
    diff = result["summary"]["difference"]
    lines: list[str] = []
    lines.append("## cofold-eval — paired benchmark report")
    lines.append("")
    lines.append(f"**{label_a}** (`{models['a']['path']}`) vs **{label_b}** (`{models['b']['path']}`)")
    lines.append("")
    lines.append("| Target set | Value |")
    lines.append("|---|---|")
    lines.append(f"| Paired targets | {targets['paired']} |")
    lines.append(f"| Rows | A: {targets['rows_a']} · B: {targets['rows_b']} |")
    lines.append(
        f"| Only in A ({targets['only_in_a']['count']}) | {_sample_ids(targets['only_in_a']['ids'])} |"
    )
    lines.append(
        f"| Only in B ({targets['only_in_b']['count']}) | {_sample_ids(targets['only_in_b']['ids'])} |"
    )
    lines.append(
        f"| Duplicate IDs | A: {targets['duplicates_a']['count']} · B: {targets['duplicates_b']['count']} |"
    )
    lines.append(
        f"| Invalid scores | A: {targets['invalid_scores_a']['count']} · B: {targets['invalid_scores_b']['count']} |"
    )
    lines.append(f"| Excluded (matched, invalid score) | {targets['excluded_matched_invalid']['count']} |")
    lines.append(
        f"| Bootstrap | {params['n_boot']:,} resamples · seed {params['seed']} · α = {params['alpha']} |"
    )
    lines.append("")
    lines.append(f"### Model summary (paired targets, n = {targets['paired']})")
    lines.append("")
    lines.extend(_summary_table_rows(result))
    lines.append("")
    lines.append(f"### Paired difference (Δ = {label_a} − {label_b})")
    lines.append("")
    lines.append("| Metric | Value |")
    lines.append("|---|---:|")
    lines.append(f"| Mean Δ (A − B) | {fmt_num(diff['mean'], 4)} |")
    lines.append(f"| Median Δ | {fmt_num(diff['median'], 4)} |")
    lines.append(f"| 95% bootstrap CI | {fmt_ci(diff['ci_low'], diff['ci_high'], 4)} |")
    lines.append(f"| Bootstrap p-value (two-sided) | {fmt_p(diff['p_value'])} |")
    lines.append(f"| Bootstrap SE | {fmt_num(diff['boot_se'], 4)} |")
    lines.append(f"| Prob. A > B (bootstrap) | {fmt_num(diff['prob_a_better'], 4)} |")
    if diff["t_stat"] is not None:
        t_text = fmt_num(diff["t_stat"], 3)
        if diff["t_stat"] == float("inf"):
            t_text = "+inf"
        elif diff["t_stat"] == float("-inf"):
            t_text = "-inf"
        lines.append(f"| Paired t | {t_text} (df = {diff['t_df']}, p {fmt_p_eq(diff['t_p_value'])}) |")
    else:
        lines.append("| Paired t | n/a |")
    lines.append(
        f"| Spearman ρ (A vs B) | {fmt_num(diff['spearman_rho'], 3)} (p {fmt_p_eq(diff['spearman_p'])}) |"
    )
    lines.append("")
    lines.append(f"**Verdict:** {verdict(result)}")
    lines.append("")

    for breakdown in result["breakdowns"]:
        if breakdown["kind"] == "group":
            lines.append(f"### Breakdown by `{breakdown['column']}`")
            lines.append("")
        else:
            lines.append(f"### Breakdown by CDR-H3 length (`{breakdown['column']}`)")
            lines.append("")
            bin_labels = " · ".join(str(g["label"]) for g in breakdown["groups"])
            edges = ", ".join(f"{e:g}" for e in breakdown["edges"])
            lines.append(f"_Bins: {bin_labels} (inclusive integer upper bounds: {edges})._")
            lines.append("")
        lines.extend(_breakdown_table(result, breakdown))
        if breakdown["kind"] == "bins" and (breakdown["skipped_empty"] or breakdown["skipped_non_numeric"]):
            lines.append("")
            lines.append(
                f"_{breakdown['skipped_empty']} target(s) without a value and "
                f"{breakdown['skipped_non_numeric']} non-numeric value(s) were left out of this breakdown._"
            )
        lines.append("")
        if breakdown["groups"] and all(g["n"] < 2 for g in breakdown["groups"]):
            lines.append("_Some groups have fewer than 2 targets; those rows show point estimates only._")
            lines.append("")

    if result.get("warnings"):
        lines.append("### Warnings")
        lines.append("")
        for warning in result["warnings"]:
            lines.append(f"- {warning}")
        lines.append("")

    if svg_path:
        lines.append(f"![cofold-eval report]({svg_path})")
        lines.append("")

    return "\n".join(lines).rstrip() + "\n"
