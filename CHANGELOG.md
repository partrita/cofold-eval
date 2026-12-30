# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.2.0] - 2026-12-30

### Changed

- **Rewritten in pure Rust** — the CLI is now a single statically linked binary (x86_64 Linux musl,
  811,736 B / 0.77 MB, stripped) with zero crate dependencies, no Python runtime, no libc and no C
  compiler needed. The v0.1.0 Python implementation remains in git history at tag `v0.1.0`.
- Statistical parity with v0.1.0: the paired bootstrap reproduces **CPython 3.12's Mersenne Twister**
  (`random.Random(seed)` via `init_by_array`, 53-bit `random()`, `floor(random() * n)` resampling) and
  CPython 3.12's **Neumaier-compensated `sum()`**, so bootstrap means, percentile CIs, p-values,
  `boot_se` and `prob_a_better` are bit-identical to the Python baseline. `mean`/`stdev`/`pearson`
  use an in-crate Shewchuk exact `fsum` (like `math.fsum`). The Student-t / Spearman p-values use the
  same regularized incomplete beta continued fraction with an in-crate Lanczos `lgamma` (Rust std has
  none) and agree with Python's `math.lgamma` path to ~1e-13 relative (identical in the Markdown and
  SVG reports; JSON `t_p_value`/`spearman_p` can differ in the last two digits).
- CLI parity preserved 1:1: `compare`, every option (`--id-col`, `--score-col`, `--label-a`,
  `--label-b`, `--group-by`, `--cdr-col`, `--cdr-bins`, `--n-boot`, `--seed`, `--alpha`, `--json`,
  `--json-out`, `--svg`, `--markdown-out`, `--quiet`), help/usage/error messages and exit codes
  (`0`/`2`) — verified by an 83-case Python-vs-Rust parity harness: **83/83 identical**
  (Markdown, SVG, stderr, exit codes, generated files byte-identical after the version string;
  JSON structurally identical with the float difference above).
- Data loading ported faithfully: UTF-8-sig decoding, a hand-written `csv.Sniffer` port over
  `, ; \t |` (quote/delimiter heuristics and the chunked frequency-consistency search),
  `csv.reader` default-dialect semantics over `str.splitlines()` lines (including quoted fields
  spanning lines in list mode), JSON array / wrapped-object / JSONL records, Python `repr` float
  cells, case-insensitive column resolution.
- Crate layout: `Cargo.toml`, `src/lib.rs` + `lib`/`main`, `tests/` (Rust integration tests replace
  the pytest suite), obsolete Python packaging (`pyproject.toml`, `src/cofold_eval/`, pytest tests,
  `dist/` wheel/sdist) removed. `scripts/make_examples.py` (CSV generator) is kept.
- `examples/report.svg`, `report.json`, `report.md` regenerated with the Rust binary for `0.2.0`
  (content otherwise unchanged; `tests/examples.rs` checks byte-for-byte reproduction).
- `ci/ci.yml` rewritten for Rust CI: `cargo fmt --check`, `cargo clippy --all-targets -D warnings`,
  `cargo test --locked`, release build, example-reproduction check, CLI exit-code smoke tests, and a
  static `x86_64-unknown-linux-musl` build job that uploads the binary as an artifact.
- Known deliberate difference: long options must be spelled out in full (argparse's unambiguous
  prefix abbreviation, e.g. `--jso` for `--json`, is not supported).

### Added

- **Benchmarks (Python v0.1.0 → Rust v0.2.0, warm median of 3 runs; Markdown/SVG byte-identical,
  JSON structurally identical)**:
  - `compare` examples (122 × 120 rows, 117 paired, 20,000 boot, group + CDR), Markdown:
    **0.425 s → 0.105 s (4.0×)**
  - same, `--json`: **0.440 s → 0.108 s (4.1×)**
  - `compare` 1,000 synthetic targets (993 paired, 20,000 boot, group + CDR), Markdown:
    **3.124 s → 0.881 s (3.5×)**
  - same, `--json`: **3.202 s → 0.843 s (3.8×)**
  - 1,000 targets, 5,000 boot, overall only, Markdown: **0.290 s → 0.076 s (3.8×)**
- 76 Rust tests (56 unit: Python-compat helpers, JSON, `fsum`/Neumaier sums, percentile, Student-t,
  paired t, Spearman, CPython-MT19937 reference vectors, paired bootstrap, CSV reader/sniffer/data
  loaders, analysis/breakdowns; 12 CLI end-to-end; 5 SVG/report; 3 committed-example checks)
  covering bootstrap reproducibility, CI width, missing targets, duplicate IDs, invalid scores,
  SVG escaping, Markdown/JSON output and CLI exit codes.
- Prebuilt static binary asset attached to the GitHub Release:
  `cofold-eval-x86_64-unknown-linux-musl`.

### Removed

- `pyproject.toml`, `src/cofold_eval/` (Python package), `tests/*.py` (pytest suite) and `dist/`
  build artifacts — the Python v0.1.0 baseline lives at tag `v0.1.0`.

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
