"""Pure-stdlib statistics for paired comparisons.

Everything here uses only the Python standard library so that ``cofold-eval``
stays dependency-free (``uvx --from ... cofold-eval`` starts in a second).
"""

from __future__ import annotations

import bisect
import math
import random
from collections.abc import Sequence

__all__ = [
    "mean",
    "median",
    "stdev",
    "percentile_sorted",
    "rankdata",
    "pearson",
    "spearman",
    "student_t_two_sided_p",
    "paired_t_test",
    "paired_bootstrap",
]


def mean(values: Sequence[float]) -> float:
    """Arithmetic mean of a non-empty sequence."""
    if not values:
        raise ValueError("mean() requires at least one value")
    return math.fsum(values) / len(values)


def median(values: Sequence[float]) -> float:
    """Median (average of the two middle values for even lengths)."""
    if not values:
        raise ValueError("median() requires at least one value")
    ordered = sorted(values)
    n = len(ordered)
    mid = n // 2
    if n % 2 == 1:
        return ordered[mid]
    return 0.5 * (ordered[mid - 1] + ordered[mid])


def stdev(values: Sequence[float]) -> float:
    """Sample standard deviation (n - 1 denominator). Returns 0.0 for n < 2."""
    n = len(values)
    if n < 2:
        return 0.0
    m = mean(values)
    variance = math.fsum((v - m) ** 2 for v in values) / (n - 1)
    return math.sqrt(max(variance, 0.0))


def percentile_sorted(sorted_values: Sequence[float], q: float) -> float:
    """Linear-interpolation percentile of an already sorted sequence.

    ``q`` is a fraction in [0, 1]; matches ``numpy.percentile`` default
    (method="linear").
    """
    if not sorted_values:
        raise ValueError("percentile_sorted() requires at least one value")
    if not 0.0 <= q <= 1.0:
        raise ValueError("q must be between 0 and 1")
    n = len(sorted_values)
    if n == 1:
        return float(sorted_values[0])
    pos = q * (n - 1)
    lo = math.floor(pos)
    hi = math.ceil(pos)
    if lo == hi:
        return float(sorted_values[lo])
    frac = pos - lo
    return sorted_values[lo] * (1.0 - frac) + sorted_values[hi] * frac


def rankdata(values: Sequence[float]) -> list[float]:
    """Average ranks (1-based), ties share the mean of their positions."""
    n = len(values)
    order = sorted(range(n), key=lambda i: values[i])
    ranks = [0.0] * n
    i = 0
    while i < n:
        j = i
        while j + 1 < n and values[order[j + 1]] == values[order[i]]:
            j += 1
        avg_rank = 0.5 * (i + j) + 1.0
        for k in range(i, j + 1):
            ranks[order[k]] = avg_rank
        i = j + 1
    return ranks


def pearson(xs: Sequence[float], ys: Sequence[float]) -> float:
    """Pearson correlation coefficient. Returns nan when undefined (zero variance)."""
    n = len(xs)
    if n != len(ys):
        raise ValueError("pearson() requires equal-length sequences")
    if n < 2:
        return float("nan")
    mx = mean(xs)
    my = mean(ys)
    sxy = math.fsum((x - mx) * (y - my) for x, y in zip(xs, ys, strict=True))
    sxx = math.fsum((x - mx) ** 2 for x in xs)
    syy = math.fsum((y - my) ** 2 for y in ys)
    if sxx <= 0.0 or syy <= 0.0:
        return float("nan")
    r = sxy / math.sqrt(sxx * syy)
    return max(-1.0, min(1.0, r))


def _betacf(a: float, b: float, x: float) -> float:
    """Continued fraction for the incomplete beta function (Lentz's method)."""
    max_iter = 300
    eps = 3e-14
    fpmin = 1e-300
    qab = a + b
    qap = a + 1.0
    qam = a - 1.0
    c = 1.0
    d = 1.0 - qab * x / qap
    if abs(d) < fpmin:
        d = fpmin
    d = 1.0 / d
    h = d
    for m in range(1, max_iter + 1):
        m2 = 2 * m
        aa = m * (b - m) * x / ((qam + m2) * (a + m2))
        d = 1.0 + aa * d
        if abs(d) < fpmin:
            d = fpmin
        c = 1.0 + aa / c
        if abs(c) < fpmin:
            c = fpmin
        d = 1.0 / d
        h *= d * c
        aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2))
        d = 1.0 + aa * d
        if abs(d) < fpmin:
            d = fpmin
        c = 1.0 + aa / c
        if abs(c) < fpmin:
            c = fpmin
        d = 1.0 / d
        delta = d * c
        h *= delta
        if abs(delta - 1.0) < eps:
            break
    return h


def _betai(a: float, b: float, x: float) -> float:
    """Regularized incomplete beta function I_x(a, b)."""
    if x <= 0.0:
        return 0.0
    if x >= 1.0:
        return 1.0
    ln_bt = math.lgamma(a + b) - math.lgamma(a) - math.lgamma(b) + a * math.log(x) + b * math.log1p(-x)
    bt = math.exp(ln_bt)
    if x < (a + 1.0) / (a + b + 2.0):
        return bt * _betacf(a, b, x) / a
    return 1.0 - bt * _betacf(b, a, 1.0 - x) / b


def student_t_two_sided_p(t: float, df: int) -> float:
    """Two-sided p-value of Student's t distribution with ``df`` degrees of freedom."""
    if df <= 0:
        return float("nan")
    if math.isnan(t):
        return float("nan")
    if math.isinf(t):
        return 0.0
    x = df / (df + t * t)
    return min(1.0, max(0.0, _betai(df / 2.0, 0.5, x)))


def paired_t_test(diffs: Sequence[float]) -> dict[str, float | int | None]:
    """Paired t statistic on per-target differences (``diffs = a - b``)."""
    n = len(diffs)
    if n < 2:
        return {"t_stat": None, "df": None, "t_p_value": None}
    m = mean(diffs)
    sd = stdev(diffs)
    if sd == 0.0:
        if m == 0.0:
            return {"t_stat": 0.0, "df": n - 1, "t_p_value": 1.0}
        return {
            "t_stat": math.copysign(float("inf"), m),
            "df": n - 1,
            "t_p_value": 0.0,
        }
    t_stat = m / (sd / math.sqrt(n))
    return {
        "t_stat": t_stat,
        "df": n - 1,
        "t_p_value": student_t_two_sided_p(t_stat, n - 1),
    }


def spearman(xs: Sequence[float], ys: Sequence[float]) -> tuple[float, float]:
    """Spearman rank correlation and its two-sided p-value (t approximation)."""
    n = len(xs)
    if n != len(ys):
        raise ValueError("spearman() requires equal-length sequences")
    if n < 3:
        return float("nan"), float("nan")
    rho = pearson(rankdata(xs), rankdata(ys))
    if math.isnan(rho):
        return float("nan"), float("nan")
    if abs(rho) >= 1.0:
        return rho, 0.0
    t_stat = rho * math.sqrt((n - 2) / (1.0 - rho * rho))
    return rho, student_t_two_sided_p(t_stat, n - 2)


def paired_bootstrap(
    diffs: Sequence[float],
    n_boot: int = 20_000,
    seed: int = 42,
    alpha: float = 0.05,
) -> dict[str, float | int | bool | None]:
    """Percentile paired bootstrap for the mean of ``diffs``.

    Resamples the per-target differences with replacement ``n_boot`` times.

    - ``mean_diff``: observed mean of ``diffs``
    - ``ci_low`` / ``ci_high``: percentile CI at level ``1 - alpha``
    - ``p_value``: two-sided bootstrap p-value using the ``+1`` correction:
      ``2 * min((1 + #{boot <= 0}), (1 + #{boot >= 0})) / (n_boot + 1)``,
      capped at 1.0
    - ``prob_a_better``: share of bootstrap means strictly greater than zero
    """
    n = len(diffs)
    if n == 0:
        raise ValueError("paired_bootstrap() requires at least one difference")
    if n_boot < 1:
        raise ValueError("n_boot must be >= 1")
    if not 0.0 < alpha < 1.0:
        raise ValueError("alpha must be between 0 and 1")

    rng = random.Random(seed)
    choices = rng.choices
    data = list(diffs)
    # ``rng.choices`` draws n indices with replacement in one C-level helper;
    # the same seed reproduces the same resamples within a Python version.
    boot_means: list[float] = [sum(choices(data, k=n)) / n for _ in range(n_boot)]
    boot_means.sort()

    observed = mean(data)
    ci_low = percentile_sorted(boot_means, alpha / 2.0)
    ci_high = percentile_sorted(boot_means, 1.0 - alpha / 2.0)

    n_le_zero = bisect.bisect_right(boot_means, 0.0)
    n_ge_zero = n_boot - bisect.bisect_left(boot_means, 0.0)
    p_value = 2.0 * min((1 + n_le_zero) / (n_boot + 1), (1 + n_ge_zero) / (n_boot + 1))
    p_value = min(1.0, p_value)

    n_gt_zero = n_boot - bisect.bisect_right(boot_means, 0.0)
    significant = p_value < alpha
    return {
        "n": n,
        "n_boot": n_boot,
        "seed": seed,
        "alpha": alpha,
        "mean_diff": observed,
        "ci_low": ci_low,
        "ci_high": ci_high,
        "p_value": p_value,
        "boot_se": stdev(boot_means),
        "prob_a_better": n_gt_zero / n_boot,
        "significant": significant,
    }
