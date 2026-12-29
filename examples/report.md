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
