"""Command line interface for cofold-eval."""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Sequence
from pathlib import Path

from . import __version__
from .analysis import DEFAULT_CDR_BINS, compare_files
from .data import DataError
from .report import render_markdown
from .svg import render_report_svg


def _parse_cdr_bins(text: str) -> tuple[float, ...]:
    parts = [p.strip() for p in text.split(",") if p.strip() != ""]
    if not parts:
        raise argparse.ArgumentTypeError("empty --cdr-bins value")
    try:
        edges = tuple(sorted(float(p) for p in parts))
    except ValueError as exc:
        raise argparse.ArgumentTypeError(f"invalid number in --cdr-bins: {exc}") from exc
    if len(set(edges)) != len(edges):
        raise argparse.ArgumentTypeError("--cdr-bins edges must be distinct")
    return edges


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="cofold-eval",
        description=(
            "Paired statistical validation for antibody-antigen co-folding benchmark tables. "
            "Compares model A vs model B on shared targets with a paired bootstrap and "
            "renders Markdown, JSON or a dependency-free SVG report."
        ),
    )
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    subparsers = parser.add_subparsers(dest="command", metavar="COMMAND")

    compare = subparsers.add_parser(
        "compare",
        help="compare two benchmark tables on shared target IDs",
        description=(
            "Inner-join model A and model B on target ID, summarise DockQ metrics, "
            "run a paired bootstrap (difference = A - B) and print a Markdown report."
        ),
    )
    compare.add_argument("model_a", help="benchmark table for model A (CSV/TSV/JSON/JSONL)")
    compare.add_argument("model_b", help="benchmark table for model B (CSV/TSV/JSON/JSONL)")
    compare.add_argument("--id-col", default=None, help="target ID column (auto-detected by default)")
    compare.add_argument(
        "--score-col", default=None, help="score column, e.g. DockQ (auto-detected by default)"
    )
    compare.add_argument("--label-a", default=None, help="display name for model A (default: file stem)")
    compare.add_argument("--label-b", default=None, help="display name for model B (default: file stem)")
    compare.add_argument(
        "--group-by",
        action="append",
        default=[],
        metavar="COLUMN",
        help="column to stratify by, e.g. format (repeatable, or comma-separated)",
    )
    compare.add_argument("--cdr-col", default=None, metavar="COLUMN", help="CDR-H3 length column for binning")
    compare.add_argument(
        "--cdr-bins",
        type=_parse_cdr_bins,
        default=DEFAULT_CDR_BINS,
        metavar="E1,E2",
        help="inclusive integer upper bounds for CDR-H3 bins (default: 11,16 → ≤11 / 12–16 / ≥17)",
    )
    compare.add_argument("--n-boot", type=int, default=20_000, help="bootstrap resamples (default: 20000)")
    compare.add_argument("--seed", type=int, default=42, help="random seed for the bootstrap (default: 42)")
    compare.add_argument("--alpha", type=float, default=0.05, help="significance level (default: 0.05)")
    compare.add_argument("--json", action="store_true", help="print machine-readable JSON to stdout")
    compare.add_argument("--json-out", metavar="FILE", help="write the JSON result to FILE")
    compare.add_argument("--svg", metavar="FILE", help="write a standalone SVG report to FILE")
    compare.add_argument("--markdown-out", metavar="FILE", help="write the Markdown report to FILE")
    compare.add_argument("--quiet", action="store_true", help="do not print the Markdown report to stdout")
    return parser


def _write_text(path: str, text: str) -> None:
    target = Path(path)
    if target.parent and str(target.parent) != "":
        target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(text, encoding="utf-8")


def _run_compare(args: argparse.Namespace) -> int:
    group_cols: list[str] = []
    for value in args.group_by:
        group_cols.extend(part.strip() for part in value.split(",") if part.strip())
    try:
        result = compare_files(
            args.model_a,
            args.model_b,
            id_col=args.id_col,
            score_col=args.score_col,
            label_a=args.label_a,
            label_b=args.label_b,
            group_cols=group_cols,
            cdr_col=args.cdr_col,
            cdr_bins=args.cdr_bins,
            n_boot=args.n_boot,
            seed=args.seed,
            alpha=args.alpha,
        )
    except DataError as exc:
        print(f"cofold-eval: error: {exc}", file=sys.stderr)
        return 2

    json_text = json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    markdown_text = render_markdown(result)

    try:
        if args.json_out:
            _write_text(args.json_out, json_text)
        if args.svg:
            _write_text(args.svg, render_report_svg(result))
        if args.markdown_out:
            _write_text(args.markdown_out, markdown_text)
    except OSError as exc:
        print(f"cofold-eval: error: cannot write output: {exc}", file=sys.stderr)
        return 2

    if args.json:
        sys.stdout.write(json_text)
    elif not args.quiet:
        sys.stdout.write(markdown_text)
        if args.svg:
            sys.stdout.write(f"\n_SVG report written to `{args.svg}`_\n")
    return 0


def main(argv: Sequence[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.command == "compare":
        return _run_compare(args)
    parser.print_help()
    return 0
