"""Loading benchmark tables (CSV, TSV, JSON, JSONL) with only the stdlib."""

from __future__ import annotations

import csv
import json
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any


class DataError(Exception):
    """Raised for unreadable or malformed inputs (reported with exit code 2)."""


@dataclass
class Table:
    """A rectangular table with string cells."""

    path: Path
    fmt: str
    columns: list[str]
    rows: list[dict[str, str]] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)


ID_CANDIDATES = (
    "target_id",
    "targetid",
    "target",
    "pdb_id",
    "pdbid",
    "complex_id",
    "structure_id",
    "entry_id",
    "id",
    "name",
)
SCORE_CANDIDATES = (
    "dockq",
    "dockq_score",
    "dockq_native",
    "dock_q",
    "score",
    "quality",
    "value",
)


def _to_cell(value: Any) -> str:
    if value is None:
        return ""
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, str):
        return value
    if isinstance(value, (int, float)):
        return repr(value) if isinstance(value, float) else str(value)
    return json.dumps(value, ensure_ascii=False)


def _detect_format(path: Path) -> str:
    suffix = path.suffix.lower()
    if suffix in {".tsv", ".tab"}:
        return "tsv"
    if suffix in {".jsonl", ".ndjson"}:
        return "jsonl"
    if suffix == ".json":
        return "json"
    if suffix in {".csv", ".txt"}:
        return "csv"
    raise DataError(
        f"unsupported file extension '{path.suffix}' for {path}; expected .csv, .tsv, .json or .jsonl"
    )


def _read_delimited(
    path: Path, forced_delimiter: str | None
) -> tuple[list[str], list[dict[str, str]], list[str]]:
    warnings: list[str] = []
    try:
        text = path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError as exc:
        raise DataError(f"{path}: not valid UTF-8 text ({exc})") from exc
    except OSError as exc:
        raise DataError(f"cannot read {path}: {exc}") from exc
    if not text.strip():
        raise DataError(f"{path} is empty")

    delimiter = forced_delimiter
    if delimiter is None:
        sample = text[:16384]
        try:
            dialect = csv.Sniffer().sniff(sample, delimiters=",;\t|")
            delimiter = dialect.delimiter
        except csv.Error:
            delimiter = ","
    if delimiter not in {",", ";", "\t", "|"}:
        delimiter = ","

    reader = csv.reader(text.splitlines(), delimiter=delimiter)
    try:
        header = next(reader)
    except StopIteration as exc:
        raise DataError(f"{path} has no header row") from exc
    columns = [h.strip() for h in header]
    if not any(columns):
        raise DataError(f"{path}: header row is empty")
    seen: set[str] = set()
    for col in columns:
        if col in seen:
            raise DataError(f"{path}: duplicate column name '{col}'")
        seen.add(col)

    rows: list[dict[str, str]] = []
    skipped = 0
    extra_cells = 0
    for raw in reader:
        if not raw or all(not cell.strip() for cell in raw):
            skipped += 1
            continue
        if len(raw) > len(columns):
            extra_cells += len(raw) - len(columns)
        cells = raw[: len(columns)] + [""] * max(0, len(columns) - len(raw))
        rows.append(
            {
                col: (cell.strip() if isinstance(cell, str) else str(cell))
                for col, cell in zip(columns, cells, strict=True)
            }
        )
    if skipped:
        warnings.append(f"{skipped} blank line(s) skipped")
    if extra_cells:
        warnings.append(f"{extra_cells} extra cell(s) beyond the header were ignored")
    if not rows:
        raise DataError(f"{path} has a header but no data rows")
    return columns, rows, warnings


def _records_to_table(data: Any, path: Path, fmt: str) -> tuple[list[str], list[dict[str, str]], list[str]]:
    if isinstance(data, dict):
        list_value = None
        for key in ("results", "data", "rows", "predictions", "records", "items"):
            if isinstance(data.get(key), list):
                list_value = data[key]
                break
        if list_value is None:
            for value in data.values():
                if isinstance(value, list):
                    list_value = value
                    break
        if list_value is None:
            raise DataError(f"{path}: JSON object has no list of records")
        data = list_value
    if not isinstance(data, list):
        raise DataError(f"{path}: expected a JSON array of objects")
    if not data:
        raise DataError(f"{path}: JSON array is empty")

    columns: list[str] = []
    seen: set[str] = set()
    normalized: list[dict[str, str]] = []
    for idx, item in enumerate(data, start=1):
        if not isinstance(item, dict):
            raise DataError(f"{path}: record {idx} is not a JSON object")
        row: dict[str, str] = {}
        for key, value in item.items():
            key_str = str(key).strip()
            if key_str not in seen:
                seen.add(key_str)
                columns.append(key_str)
            row[key_str] = _to_cell(value).strip() if isinstance(value, str) else _to_cell(value)
        normalized.append(row)
    for row in normalized:
        for col in columns:
            row.setdefault(col, "")
    return columns, normalized, []


def _read_json(path: Path) -> tuple[list[str], list[dict[str, str]], list[str]]:
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
    except OSError as exc:
        raise DataError(f"cannot read {path}: {exc}") from exc
    except json.JSONDecodeError as exc:
        raise DataError(f"{path}: invalid JSON ({exc})") from exc
    return _records_to_table(data, path, "json")


def _read_jsonl(path: Path) -> tuple[list[str], list[dict[str, str]], list[str]]:
    try:
        lines = path.read_text(encoding="utf-8-sig").splitlines()
    except OSError as exc:
        raise DataError(f"cannot read {path}: {exc}") from exc
    records: list[dict[str, Any]] = []
    for line_no, line in enumerate(lines, start=1):
        if not line.strip():
            continue
        try:
            obj = json.loads(line)
        except json.JSONDecodeError as exc:
            raise DataError(f"{path}:{line_no}: invalid JSON ({exc})") from exc
        if not isinstance(obj, dict):
            raise DataError(f"{path}:{line_no}: each JSONL line must be an object")
        records.append(obj)
    if not records:
        raise DataError(f"{path} has no JSONL records")
    return _records_to_table(records, path, "jsonl")


def load_table(path: str | Path) -> Table:
    """Load a benchmark table from CSV, TSV, JSON or JSONL."""
    path = Path(path)
    if not path.exists():
        raise DataError(f"file not found: {path}")
    if path.is_dir():
        raise DataError(f"expected a file but got a directory: {path}")
    fmt = _detect_format(path)
    if fmt in {"csv", "tsv"}:
        delimiter = "\t" if fmt == "tsv" else None
        columns, rows, warnings = _read_delimited(path, delimiter)
    elif fmt == "json":
        columns, rows, warnings = _read_json(path)
    else:
        columns, rows, warnings = _read_jsonl(path)
    return Table(path=path, fmt=fmt, columns=columns, rows=rows, warnings=warnings)


def resolve_column(
    table: Table,
    requested: str | None,
    role: str,
    candidates: tuple[str, ...],
    flag: str,
) -> str:
    """Resolve a column name: explicit (exact, then case-insensitive) or auto-detected."""
    columns = table.columns
    folded = {col.casefold(): col for col in columns}
    if requested:
        if requested in columns:
            return requested
        if requested.casefold() in folded:
            return folded[requested.casefold()]
        raise DataError(
            f"{table.path}: --{flag} column '{requested}' not found. Available columns: {', '.join(columns)}"
        )
    for cand in candidates:
        if cand.casefold() in folded:
            return folded[cand.casefold()]
    raise DataError(
        f"{table.path}: could not auto-detect the {role} column "
        f"(tried: {', '.join(candidates)}). Pass --{flag}. "
        f"Available columns: {', '.join(columns)}"
    )
