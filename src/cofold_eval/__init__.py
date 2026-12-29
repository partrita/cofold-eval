"""cofold-eval: paired statistical validation for antibody-antigen co-folding benchmarks."""

from __future__ import annotations

__version__ = "0.1.0"

from .analysis import compare_files, compare_tables  # noqa: F401

__all__ = ["__version__", "compare_files", "compare_tables"]
