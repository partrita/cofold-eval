# cofold-eval

[![CI](https://github.com/partrita/cofold-eval/actions/workflows/ci.yml/badge.svg)](https://github.com/partrita/cofold-eval/actions/workflows/ci.yml)
[![GitHub release](https://img.shields.io/github/v/release/partrita/cofold-eval?color=blue)](https://github.com/partrita/cofold-eval/releases)
[![Python 3.10+](https://img.shields.io/badge/python-3.10%2B-3776AB.svg?logo=python&logoColor=white)](pyproject.toml)
[![dependencies: none](https://img.shields.io/badge/dependencies-none-brightgreen.svg)](pyproject.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow.svg)](LICENSE)

**Is model B really better than model A — or was it just luckier on the targets it scored?**

`cofold-eval` takes two antibody–antigen co-folding benchmark tables (CSV / TSV / JSON / JSONL) and answers that question in under a second: it inner-joins on target ID, runs a **paired bootstrap** on the per-target DockQ differences, reports the effect size with a 95% CI and two-sided p-value, breaks the comparison down by format (Fab / VHH) or CDR-H3 length, and renders a staple-free **SVG report** — all with pure Python stdlib (no numpy, pandas or matplotlib).

![cofold-eval report](examples/report.svg)

## Why this exists

Co-folding leaderboards usually compare **mean DockQ** on whatever targets each model happened to evaluate. That number hides three problems:

1. **Unpaired target sets.** If model B skipped the 3 hardest targets, its mean is not comparable to model A's.
2. **Target difficulty dominates.** Two models on the same target rise and fall together; treating the scores as independent samples underestimates how consistent the difference is.
3. **A mean gap of 0.01 can be noise.** A 95% bootstrap CI over paired differences tells you immediately whether the gap is separable from zero, and stratified breakdowns show *where* the gap comes from (e.g. VHH and long CDR-H3 loops).

`cofold-eval` does the paired, per-target comparison and prints a compact Markdown report you can paste into a PR, README or lab notebook.

## Quick start

No install needed — run straight from git with [`uvx`](https://docs.astral.sh/uv/):

```bash
uvx --from git+https://github.com/partrita/cofold-eval \
  cofold-eval compare examples/OFold-High.csv examples/OpenDDE-v2.csv \
  --group-by format --cdr-col cdr_h3_len --svg report.svg
```

Or install it:

```bash
pip install git+https://github.com/partrita/cofold-eval
# PyPI release is planned — until then install from git (or clone + pip install -e .)
```

Expected input — one row per scored complex, any of CSV, TSV, JSON array or JSONL:

```csv
target_id,format,cdr_h3_len,DockQ
4MSP_HL,Fab,10,0.4482
9OPD_HL,VHH,11,0.7907
8D70_HL,VHH,24,0.3422
```

- The **ID** column is auto-detected (`target_id`, `target`, `pdb_id`, `complex_id`, `id`, …), override with `--id-col`.
- The **score** column is auto-detected (`DockQ`, `dockq_score`, `score`, …), override with `--score-col`.
- Only **shared target IDs** are compared (inner join). Targets present in only one table, duplicate IDs and unusable scores (`nan`, `inf`, empty, text) are counted and listed in the report.
- When an ID appears more than once, the first row wins and the ID is flagged as a duplicate.

## What it computes

| Quantity | Definition |
|---|---|
| Per-target difference | `Δ_i = A_i − B_i` (so **negative Δ ⇒ model B scores higher**) |
| Model summary | mean, median, SD, min, max and the share of targets at DockQ **≥ 0.23** (Acceptable), **≥ 0.49** (Medium), **≥ 0.80** (High) |
| 95% CI of mean Δ | percentile paired bootstrap, 20,000 resamples by default, `--seed 42` for reproducibility |
| Bootstrap p-value | two-sided, `2 · min((1 + #{boot ≤ 0}), (1 + #{boot ≥ 0})) / (B + 1)`, capped at 1.0 |
| Paired t | `mean(Δ) / (SD(Δ) / √n)`, df = n − 1, two-sided p from the exact t distribution (incomplete beta) |
| Spearman ρ | rank correlation between model A and model B across paired targets (ties handled with average ranks) |
| Stratified breakdown | same stats per group (`--group-by format`) and per CDR-H3 length bin (`--cdr-col cdr_h3_len`, default bins ≤11 / 12–16 / ≥17; change with `--cdr-bins 8,12,16`) |

DockQ thresholds follow Basu & Wallner, *PLoS ONE* 2016.

## Example output

`examples/OFold-High.csv` (122 rows) and `examples/OpenDDE-v2.csv` (120 rows) are **synthetic** benchmark tables shipped with the repo (regenerate with `python scripts/make_examples.py`). Model B is simulated to have a real edge on VHH and long CDR-H3 loops; the tables deliberately contain 5 targets only in A, 2 only in B and 1 duplicate row.

```text
$ cofold-eval compare examples/OFold-High.csv examples/OpenDDE-v2.csv \
    --group-by format --cdr-col cdr_h3_len
```

```markdown
## cofold-eval — paired benchmark report

**OFold-High** (`examples/OFold-High.csv`) vs **OpenDDE-v2** (`examples/OpenDDE-v2.csv`)

| Target set | Value |
|---|---|
| Paired targets | 117 |
| Rows | A: 122 · B: 120 |
| Only in A (5) | 1UDE_HL, 2QHK_HL, 5MI4_HL, K7QX_HL, K7QY_HL |
| Only in B (2) | M3RT_HL, M3RU_HL |
| Duplicate IDs | A: 0 · B: 1 |
| Invalid scores | A: 0 · B: 0 |
| Excluded (matched, invalid score) | 0 |
| Bootstrap | 20,000 resamples · seed 42 · α = 0.05 |

### Model summary (paired targets, n = 117)

| Model | n | Mean DockQ | Median | SD | Min | Max | ≥0.23 Acceptable | ≥0.49 Medium | ≥0.80 High |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| OFold-High | 117 | 0.5070 | 0.5057 | 0.1826 | 0.021 | 0.898 | 94.0% | 51.3% | 6.8% |
| OpenDDE-v2 | 117 | 0.5572 | 0.5653 | 0.1782 | 0.161 | 0.990 | 98.3% | 64.1% | 9.4% |

### Paired difference (Δ = OFold-High − OpenDDE-v2)

| Metric | Value |
|---|---:|
| Mean Δ (A − B) | -0.0502 |
| Median Δ | -0.0379 |
| 95% bootstrap CI | [-0.0680, -0.0324] |
| Bootstrap p-value (two-sided) | <0.0001 |
| Bootstrap SE | 0.0091 |
| Prob. A > B (bootstrap) | 0.0000 |
| Paired t | -5.481 (df = 116, p < 0.0001) |
| Spearman ρ (A vs B) | 0.830 (p < 0.0001) |

**Verdict:** **OpenDDE-v2** is significantly better than OFold-High on paired targets: Δ = -0.0502 (95% CI [-0.0680, -0.0324], bootstrap p < 0.0001; α = 0.05). Δ is defined as OFold-High − OpenDDE-v2.

### Breakdown by `format`

| Group | n | OFold-High mean | OpenDDE-v2 mean | Δ (A − B) | 95% CI | p | A ≥0.23 | B ≥0.23 | A ≥0.49 | B ≥0.49 | A ≥0.80 | B ≥0.80 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Fab | 63 | 0.5007 | 0.5185 | -0.0179 | [-0.0388, 0.0029] | 0.0898 | 95.2% | 98.4% | 42.9% | 52.4% | 9.5% | 9.5% |
| VHH | 54 | 0.5144 | 0.6023 | -0.0879 | [-0.1151, -0.0619] | <0.0001 | 92.6% | 98.1% | 61.1% | 77.8% | 3.7% | 9.3% |

### Breakdown by CDR-H3 length (`cdr_h3_len`)

_Bins: ≤11 · 12–16 · ≥17 (inclusive integer upper bounds: 11, 16)._

| Group | n | OFold-High mean | OpenDDE-v2 mean | Δ (A − B) | 95% CI | p | A ≥0.23 | B ≥0.23 | A ≥0.49 | B ≥0.49 | A ≥0.80 | B ≥0.80 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| ≤11 | 25 | 0.5397 | 0.5655 | -0.0258 | [-0.0565, 0.0057] | 0.1070 | 100.0% | 100.0% | 52.0% | 64.0% | 4.0% | 4.0% |
| 12–16 | 42 | 0.5017 | 0.5500 | -0.0483 | [-0.0769, -0.0208] | 0.00070 | 92.9% | 95.2% | 47.6% | 61.9% | 11.9% | 11.9% |
| ≥17 | 50 | 0.4951 | 0.5591 | -0.0640 | [-0.0948, -0.0347] | <0.0001 | 92.0% | 100.0% | 54.0% | 66.0% | 4.0% | 10.0% |
```

Reading the story: overall **−0.0502** DockQ for A − B (p < 0.0001), but the benefit is **concentrated in VHH (−0.0879) and longer CDR-H3 loops (≥17: −0.0640)** while Fab is not significantly different (p = 0.0898). `examples/report.md`, `examples/report.json` and `examples/report.svg` are the exact files produced by the command above.

### The SVG report

`--svg report.svg` writes one self-contained SVG (no scripts, no `<style>`, no external fonts) with three panels:

- **Summary cards** — mean DockQ of each model, mean Δ with 95% CI, bootstrap p-value and a significance pill.
- **Forest plot** — Δ (A − B) with 95% bootstrap CI for the overall set, each `--group-by` group and each CDR-H3 bin; green = CI excludes zero, grey = CI spans zero. The numeric column on the right repeats `Δ [95% CI]` and `p`.
- **Grouped bars + threshold table** — mean DockQ per group with the 0.23 / 0.49 / 0.80 DockQ threshold lines, and the full Acceptable/Medium/High success-rate table.

The SVG renders in browsers, VS Code and GitHub READMEs (see the top of this file).

## CLI reference

```text
cofold-eval compare MODEL_A MODEL_B [options]
```

| Option | Default | Description |
|---|---|---|
| `--id-col COLUMN` | auto | Target ID column |
| `--score-col COLUMN` | auto | Score column (e.g. `DockQ`) |
| `--label-a NAME`, `--label-b NAME` | file stem | Display names used in reports |
| `--group-by COLUMN` | — | Stratify by a column (e.g. `format`); repeatable or comma-separated |
| `--cdr-col COLUMN` | — | CDR-H3 length column to bin |
| `--cdr-bins E1,E2` | `11,16` | Inclusive integer upper bounds → `≤11`, `12–16`, `≥17` |
| `--n-boot N` | `20000` | Bootstrap resamples |
| `--seed N` | `42` | Random seed (results are reproducible) |
| `--alpha VAL` | `0.05` | Significance level for CI and verdict |
| `--json` | off | Print the JSON result to stdout instead of Markdown |
| `--json-out FILE` | — | Write the JSON result to a file |
| `--svg FILE` | — | Write the SVG report |
| `--markdown-out FILE` | — | Write the Markdown report |
| `--quiet` | off | Suppress the Markdown report on stdout |
| `--version` | — | Show version |

**Exit codes:** `0` success · `2` input/usage error (missing file, unknown column, fewer than 2 paired targets, invalid flag values). Errors go to stderr with a clear message.

### JSON output

`--json` (or `--json-out report.json`) gives the full machine-readable result:

```json
{
  "tool": "cofold-eval",
  "version": "0.1.0",
  "models": {
    "a": { "label": "OFold-High", "path": "examples/OFold-High.csv", "id_col": "target_id", "score_col": "DockQ" },
    "b": { "label": "OpenDDE-v2", "path": "examples/OpenDDE-v2.csv", "id_col": "target_id", "score_col": "DockQ" }
  },
  "parameters": { "n_boot": 20000, "seed": 42, "alpha": 0.05, "thresholds": { "acceptable": 0.23, "medium": 0.49, "high": 0.8 } },
  "targets": {
    "rows_a": 122, "rows_b": 120, "paired": 117,
    "only_in_a": { "count": 5, "ids": ["1UDE_HL", "2QHK_HL", "5MI4_HL", "K7QX_HL", "K7QY_HL"] },
    "only_in_b": { "count": 2, "ids": ["M3RT_HL", "M3RU_HL"] },
    "duplicates_b": { "count": 1, "ids": ["4MSP_HL"] }
  },
  "summary": {
    "n": 117,
    "model_a": { "n": 117, "mean": 0.50702, "median": 0.5057, "acceptable_rate": 0.9402 },
    "model_b": { "n": 117, "mean": 0.55722, "median": 0.5653, "acceptable_rate": 0.9829 },
    "difference": {
      "definition": "model_a - model_b",
      "mean": -0.05020, "ci_low": -0.06800, "ci_high": -0.03238,
      "p_value": 9.9995e-05, "significant": true,
      "t_stat": -5.4814, "t_df": 116, "t_p_value": 2.4952e-07,
      "spearman_rho": 0.8305, "spearman_p": 5.35e-31
    }
  },
  "breakdowns": [
    { "column": "format", "kind": "group", "groups": [ { "label": "Fab", "n": 63, "model_a": {}, "model_b": {}, "difference": {} } ] },
    { "column": "cdr_h3_len", "kind": "bins", "edges": [11.0, 16.0], "groups": [] }
  ]
}
```

(Excerpt — the real file has every field and every group.)

## Development

```bash
git clone https://github.com/partrita/cofold-eval && cd cofold-eval
python -m venv .venv && . .venv/bin/activate
pip install -e ".[dev]"
pytest                 # 50 tests: bootstrap reproducibility, CI coverage, missing targets, SVG, CLI exit codes
ruff check .
python scripts/make_examples.py   # regenerate the synthetic example CSVs
```

GitHub Actions CI is defined in [`ci/ci.yml`](ci/ci.yml) — copy it to `.github/workflows/ci.yml` to enable the workflow (and the CI badge at the top of this README).

Layout:

```text
src/cofold_eval/
  cli.py       argparse CLI (compare subcommand, exit codes)
  data.py      CSV/TSV/JSON/JSONL loading, delimiter sniffing, column resolution
  analysis.py  inner join, per-target pairing, summaries, stratified breakdowns
  stats.py     pure-stdlib mean/median/SD, percentiles, Student-t CDF, paired bootstrap, Spearman
  report.py    Markdown report + verdict formatting
  svg.py       dependency-free SVG report (cards, forest plot, bars, table)
examples/      synthetic benchmark tables + generated report.svg / report.md / report.json
scripts/       make_examples.py (deterministic sample data generator)
tests/         pytest suite (no external dependencies)
```

## Method notes & limitations

- The paired bootstrap resamples **targets** with replacement; it assumes targets are an exchangeable sample of the benchmark population. It does not assume normality of Δ.
- The bootstrap p-value uses the standard `+1` correction, so the smallest attainable two-sided p-value is `2 / (n_boot + 1)` (≈ 0.0001 at 20,000 resamples).
- Group CIs are computed independently with derived seeds (`seed + 7919·k + group`) and are **not** adjusted for multiple comparisons. With `--alpha 0.05` and 10 groups, expect occasional false positives — plan the contrast before looking, or treat group p-values as exploratory.
- Groups with `n = 1` show a point estimate only (CI and p are `n/a`).
- Only the paired (shared) targets enter the summary; targets present in one table only are listed for transparency but never scored.
- Score parsing rejects `nan`, `inf` and non-numeric cells; those rows are counted under *Invalid scores* and listed in JSON.
- `--seed` makes results reproducible for a given Python version (`random.Random.choices`).

## Roadmap

- [ ] Publish to PyPI (`pip install cofold-eval`)
- [ ] More than two models + Holm/Benjamini–Hochberg adjustment
- [ ] Optional DockQ-v2 / interface-contact score columns and custom thresholds
- [ ] `--fail-on-regression` CI gate and a `cofold-eval diff` per-target CSV export
- [ ] HTML report with per-target scatter (A vs B)

## License

MIT © 2026 Taeyoon Kim — see [LICENSE](LICENSE).
