# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-29

### Added

- `cofold-eval compare MODEL_A MODEL_B` command: inner join on target ID with reporting of unpaired targets, duplicate IDs and invalid scores.
- Paired bootstrap (default 20,000 resamples, reproducible with `--seed`) reporting mean Δ (A − B), percentile 95% CI, two-sided bootstrap p-value (with `+1` correction), paired t statistic and Spearman ρ.
- DockQ summary metrics: mean, median, SD, min, max and Acceptable (≥0.23) / Medium (≥0.49) / High (≥0.80) success rates.
- Stratified breakdowns with `--group-by COLUMN` (e.g. `format`) and CDR-H3 length bins (`--cdr-col`, `--cdr-bins`).
- Output formats: Markdown report on stdout, `--json` / `--json-out`, `--markdown-out`, and a dependency-free SVG report (`--svg`) with summary cards, forest plot, grouped bars and a threshold-rate table.
- CSV / TSV / JSON array / JSONL inputs with automatic ID and score column detection.
- Synthetic example benchmark pair (`examples/OFold-High.csv` vs `examples/OpenDDE-v2.csv`) and the generated `examples/report.svg`, `report.md`, `report.json`.
- 50 pytest tests covering bootstrap reproducibility, CI width, missing targets, SVG rendering, Markdown/JSON output and CLI exit codes.

[0.1.0]: https://github.com/partrita/cofold-eval/releases/tag/v0.1.0
