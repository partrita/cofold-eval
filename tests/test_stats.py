from __future__ import annotations

import math

import pytest

from cofold_eval.stats import (
    mean,
    median,
    paired_bootstrap,
    paired_t_test,
    pearson,
    percentile_sorted,
    rankdata,
    spearman,
    stdev,
    student_t_two_sided_p,
)


def test_mean_median_stdev_basics():
    values = [0.1, 0.2, 0.3, 0.4]
    assert mean(values) == pytest.approx(0.25)
    assert median(values) == pytest.approx(0.25)
    assert median([3.0, 1.0, 2.0]) == pytest.approx(2.0)
    assert stdev(values) == pytest.approx(0.12909944487358055)
    assert stdev([1.0]) == 0.0
    with pytest.raises(ValueError):
        mean([])
    with pytest.raises(ValueError):
        median([])


def test_percentile_matches_numpy_linear():
    data = [1.0, 2.0, 3.0, 4.0]
    assert percentile_sorted(data, 0.25) == pytest.approx(1.75)
    assert percentile_sorted(data, 0.50) == pytest.approx(2.5)
    assert percentile_sorted(data, 0.75) == pytest.approx(3.25)
    assert percentile_sorted(data, 0.0) == pytest.approx(1.0)
    assert percentile_sorted(data, 1.0) == pytest.approx(4.0)
    assert percentile_sorted([7.0], 0.1) == pytest.approx(7.0)
    with pytest.raises(ValueError):
        percentile_sorted([], 0.5)
    with pytest.raises(ValueError):
        percentile_sorted(data, 1.5)


def test_rankdata_handles_ties():
    assert rankdata([10.0, 20.0, 20.0, 30.0]) == [1.0, 2.5, 2.5, 4.0]
    assert rankdata([3.0, 1.0, 2.0]) == [3.0, 1.0, 2.0]


def test_pearson_and_spearman_reference_values():
    assert pearson([1, 2, 3], [2, 4, 6]) == pytest.approx(1.0)
    assert pearson([1, 2, 3], [6, 4, 2]) == pytest.approx(-1.0)
    assert math.isnan(pearson([1, 1, 1], [1, 2, 3]))

    rho, p = spearman([1, 2, 3, 4, 5, 6, 7, 8], [2, 1, 4, 3, 6, 5, 8, 7])
    assert rho == pytest.approx(0.9047619047619048, abs=1e-12)
    assert p == pytest.approx(0.002008275505429469, rel=1e-6)

    rho_t, p_t = spearman([1, 2, 2, 3, 4, 5, 5, 6], [1, 3, 2, 4, 4, 6, 5, 8])
    assert rho_t == pytest.approx(0.9818362138701556, abs=1e-12)
    assert p_t == pytest.approx(1.4778281813657986e-05, rel=1e-6)


def test_student_t_two_sided_p_reference_values():
    assert student_t_two_sided_p(2.0, 10) == pytest.approx(0.07338803477074037, rel=1e-9)
    assert student_t_two_sided_p(1.0, 1) == pytest.approx(0.5, rel=1e-9)
    assert student_t_two_sided_p(2.228, 10) == pytest.approx(0.05001177181711132, rel=1e-9)
    assert student_t_two_sided_p(-5.481, 116) == pytest.approx(2.4997559241685717e-07, rel=1e-9)
    assert student_t_two_sided_p(0.0, 5) == pytest.approx(1.0)
    assert student_t_two_sided_p(float("inf"), 5) == 0.0
    assert math.isnan(student_t_two_sided_p(1.0, 0))


def test_paired_t_test():
    diffs = [-0.05, -0.02, -0.04, 0.01, -0.03]
    result = paired_t_test(diffs)
    assert result["df"] == 4
    assert result["t_stat"] == pytest.approx(mean(diffs) / (stdev(diffs) / math.sqrt(5)))
    assert 0.0 <= result["t_p_value"] <= 1.0

    const = paired_t_test([0.02, 0.02, 0.02])
    assert const["t_stat"] == float("inf")
    assert const["t_p_value"] == 0.0
    zero = paired_t_test([0.0, 0.0, 0.0])
    assert zero["t_stat"] == 0.0 and zero["t_p_value"] == 1.0
    assert paired_t_test([0.1])["t_stat"] is None


def test_paired_bootstrap_is_reproducible_with_seed():
    diffs = [-0.05, -0.01, -0.08, 0.02, -0.04, -0.07, 0.01, -0.03, -0.06, -0.02] * 5
    first = paired_bootstrap(diffs, n_boot=2000, seed=7)
    second = paired_bootstrap(diffs, n_boot=2000, seed=7)
    assert first == second
    other = paired_bootstrap(diffs, n_boot=2000, seed=8)
    assert other["ci_low"] != first["ci_low"] or other["ci_high"] != first["ci_high"]
    # same observed mean regardless of seed
    assert other["mean_diff"] == pytest.approx(first["mean_diff"])


def test_paired_bootstrap_ci_brackets_mean_and_has_expected_width():
    diffs = [-0.05, -0.01, -0.08, 0.02, -0.04, -0.07, 0.01, -0.03, -0.06, -0.02] * 30
    result = paired_bootstrap(diffs, n_boot=5000, seed=42, alpha=0.05)
    assert result["ci_low"] < result["mean_diff"] < result["ci_high"]
    se_normal = stdev(diffs) / math.sqrt(len(diffs))
    half_width = (result["ci_high"] - result["ci_low"]) / 2.0
    # percentile bootstrap CI should be close to the normal-theory 1.96*SE width
    assert half_width == pytest.approx(1.96 * se_normal, rel=0.15)
    assert result["boot_se"] == pytest.approx(se_normal, rel=0.15)
    assert 0.0 <= result["p_value"] <= 1.0


def test_paired_bootstrap_p_value_and_sign_symmetry():
    positive = [0.05 + 0.001 * i for i in range(40)]
    res_pos = paired_bootstrap(positive, n_boot=2000, seed=3)
    res_neg = paired_bootstrap([-v for v in positive], n_boot=2000, seed=3)
    # minimum attainable p with the +1 correction
    assert res_pos["p_value"] == pytest.approx(2.0 / (2000 + 1))
    assert res_pos["p_value"] == pytest.approx(res_neg["p_value"])
    assert res_pos["significant"] is True
    assert res_pos["prob_a_better"] == 1.0
    assert res_neg["prob_a_better"] == 0.0
    assert res_neg["ci_high"] < 0 < res_pos["ci_low"]


def test_paired_bootstrap_null_effect_is_not_significant():
    diffs = [0.01, -0.01, 0.02, -0.02, 0.0, 0.005, -0.005, 0.015, -0.015, 0.0] * 4
    result = paired_bootstrap(diffs, n_boot=3000, seed=11)
    assert result["p_value"] > 0.05
    assert result["significant"] is False
    assert result["ci_low"] < 0 < result["ci_high"]


def test_paired_bootstrap_all_zero_and_single_value():
    zeros = paired_bootstrap([0.0, 0.0, 0.0], n_boot=200, seed=1)
    assert zeros["ci_low"] == 0.0 and zeros["ci_high"] == 0.0
    assert zeros["p_value"] == pytest.approx(1.0)
    assert zeros["boot_se"] == 0.0

    single = paired_bootstrap([0.123], n_boot=200, seed=1)
    assert single["ci_low"] == pytest.approx(0.123)
    assert single["ci_high"] == pytest.approx(0.123)
    assert 0.0 < single["p_value"] <= 1.0


def test_paired_bootstrap_validates_arguments():
    with pytest.raises(ValueError):
        paired_bootstrap([])
    with pytest.raises(ValueError):
        paired_bootstrap([0.1], n_boot=0)
    with pytest.raises(ValueError):
        paired_bootstrap([0.1], alpha=0.0)
