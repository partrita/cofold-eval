#!/usr/bin/env python3
"""Generate the synthetic example benchmark tables in ``examples/``.

The numbers are simulated (not real predictions): 120 antibody-antigen targets
modeled as "OFold-High" (model A) and "OpenDDE-v2" (model B), with a small,
deliberate advantage for model B on VHH and long CDR-H3 targets. Model B's
table is missing 3 targets, adds 2 of its own and repeats one row, so the
example also exercises the inner join and the target-set diff.

Usage::

    python scripts/make_examples.py
"""

from __future__ import annotations

import csv
import random
from pathlib import Path

SEED = 20261229
N_TARGETS = 120
OUT_DIR = Path(__file__).resolve().parent.parent / "examples"

# Two-letter fragment codes to make PDB-like, reproducible target IDs.
_PDB_CHARS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"


def _pdb_like_id(rng: random.Random, used: set[str]) -> str:
    while True:
        code = "".join(rng.choice(_PDB_CHARS) for _ in range(4))
        if code[0] in "123456789" and code not in used:
            used.add(code)
            return f"{code}_HL"


def _clip(value: float, low: float = 0.01, high: float = 0.99) -> float:
    return max(low, min(high, value))


def main() -> None:
    rng = random.Random(SEED)
    OUT_DIR.mkdir(parents=True, exist_ok=True)

    used: set[str] = set()
    records: list[dict[str, object]] = []
    for _ in range(N_TARGETS):
        target_id = _pdb_like_id(rng, used)
        is_vhh = rng.random() < 0.42
        if is_vhh:
            cdr_len = rng.randint(8, 25)
        else:
            cdr_len = rng.randint(9, 19)
        latent = _clip(rng.gauss(0.52, 0.17))
        # A is the "first" model; B has a real edge on VHH and long CDR-H3 loops.
        edge = 0.060 if is_vhh else 0.006
        if cdr_len >= 15:
            edge += 0.020
        score_a = _clip(latent + rng.gauss(0.0, 0.065))
        score_b = _clip(latent + edge + rng.gauss(0.0, 0.060))
        records.append(
            {
                "target_id": target_id,
                "format": "VHH" if is_vhh else "Fab",
                "cdr_h3_len": cdr_len,
                "DockQ_a": round(score_a, 4),
                "DockQ_b": round(score_b, 4),
            }
        )

    header = ["target_id", "format", "cdr_h3_len", "DockQ"]

    # Model A: all 120 simulated targets + 2 private targets nobody else scored.
    rows_a = [
        {k: rec[k] for k in ("target_id", "format", "cdr_h3_len")} | {"DockQ": rec["DockQ_a"]}
        for rec in records
    ]
    for extra in ("K7QX_HL", "K7QY_HL"):
        rows_a.append(
            {
                "target_id": extra,
                "format": "Fab",
                "cdr_h3_len": rng.randint(10, 16),
                "DockQ": round(_clip(rng.gauss(0.45, 0.15)), 4),
            }
        )

    # Model B: drops 3 targets, adds 2 private targets, repeats the first row once.
    dropped_indices = {5, 37, 88}
    rows_b: list[dict[str, object]] = []
    for idx, rec in enumerate(records):
        if idx in dropped_indices:
            continue
        rows_b.append({k: rec[k] for k in ("target_id", "format", "cdr_h3_len")} | {"DockQ": rec["DockQ_b"]})
    for extra in ("M3RT_HL", "M3RU_HL"):
        rows_b.append(
            {
                "target_id": extra,
                "format": "VHH",
                "cdr_h3_len": rng.randint(14, 22),
                "DockQ": round(_clip(rng.gauss(0.58, 0.14)), 4),
            }
        )
    rows_b.append(dict(rows_b[0]))  # duplicated row -> duplicate target_id

    with (OUT_DIR / "OFold-High.csv").open("w", newline="", encoding="utf-8") as fh:
        writer = csv.DictWriter(fh, fieldnames=header, lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows_a)
    with (OUT_DIR / "OpenDDE-v2.csv").open("w", newline="", encoding="utf-8") as fh:
        writer = csv.DictWriter(fh, fieldnames=header, lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows_b)

    print(f"wrote {len(rows_a)} rows -> {OUT_DIR / 'OFold-High.csv'}")
    print(f"wrote {len(rows_b)} rows -> {OUT_DIR / 'OpenDDE-v2.csv'}")


if __name__ == "__main__":
    main()
