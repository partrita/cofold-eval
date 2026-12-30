//! Statistics for paired comparisons — pure Rust, no external crates.
//!
//! Mirrors the Python v0.1.0 `stats.py` formulas exactly:
//! - `mean`/`stdev`/`pearson` use exact Shewchuk summation (Python `math.fsum`)
//! - the paired bootstrap reproduces CPython's Mersenne Twister (`random.Random(seed)`),
//!   `random.choices` (`floor(random() * n)`) and Python 3.12's Neumaier-compensated
//!   `sum()`, so bootstrap resamples, CIs and p-values are bit-identical to the Python
//!   baseline on CPython 3.12.
//! - the Student-t p-value uses the same regularized incomplete beta continued fraction;
//!   `lgamma` is implemented in-crate (Rust's std does not provide it) with Lanczos
//!   coefficients, matching Python's `math.lgamma`-based p-values to ~1e-12 relative.

/// Error raised by statistical helpers for invalid arguments (ValueError equivalent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatsError(pub String);

impl std::fmt::Display for StatsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StatsError {}

/// Exact floating-point summation (Shewchuk expansion, like CPython `math.fsum`).
pub fn fsum(values: &[f64]) -> f64 {
    // Handle non-finite inputs the way math.fsum does.
    let mut seen_pos_inf = false;
    let mut seen_neg_inf = false;
    for v in values {
        if v.is_nan() {
            return f64::NAN;
        }
        if v.is_infinite() {
            if *v > 0.0 {
                seen_pos_inf = true;
            } else {
                seen_neg_inf = true;
            }
        }
    }
    if seen_pos_inf && seen_neg_inf {
        return f64::NAN;
    }
    if seen_pos_inf {
        return f64::INFINITY;
    }
    if seen_neg_inf {
        return f64::NEG_INFINITY;
    }

    let mut partials: Vec<f64> = Vec::new();
    for &x0 in values {
        let mut x = x0;
        let mut i = 0usize;
        for j in 0..partials.len() {
            let mut y = partials[j];
            if x.abs() < y.abs() {
                std::mem::swap(&mut x, &mut y);
            }
            let hi = x + y;
            let lo = y - (hi - x);
            if lo != 0.0 {
                partials[i] = lo;
                i += 1;
            }
            x = hi;
        }
        partials.truncate(i);
        partials.push(x);
    }
    // Final rounding correction (CPython m_fsum's half-even fix-up).
    let mut n = partials.len();
    if n == 0 {
        return 0.0;
    }
    let mut hi = partials[n - 1];
    n -= 1;
    let mut lo = 0.0;
    while n > 0 {
        let x = hi;
        n -= 1;
        let y = partials[n];
        hi = x + y;
        let yr = hi - x;
        lo = y - yr;
        if lo != 0.0 {
            break;
        }
    }
    if n > 0 && ((lo < 0.0 && partials[n - 1] < 0.0) || (lo > 0.0 && partials[n - 1] > 0.0)) {
        let y = lo * 2.0;
        let x = hi + y;
        let yr = x - hi;
        if y == yr {
            hi = x;
        }
    }
    hi
}

/// CPython 3.12 builtin `sum()` over floats: Neumaier compensated summation.
/// (`sum(choices(data, k=n))` in the Python bootstrap.)
pub fn py_sum(values: &[f64]) -> f64 {
    let mut f_result = 0.0f64;
    let mut c_sum = 0.0f64;
    let mut started = false;
    for &x in values {
        if !started {
            f_result = x;
            started = true;
            continue;
        }
        let t = f_result + x;
        if f_result.abs() >= x.abs() {
            c_sum += (f_result - t) + x;
        } else {
            c_sum += (x - t) + f_result;
        }
        f_result = t;
    }
    f_result + c_sum
}

/// Arithmetic mean of a non-empty slice (exact fsum / n).
pub fn mean(values: &[f64]) -> Result<f64, StatsError> {
    if values.is_empty() {
        return Err(StatsError("mean() requires at least one value".to_string()));
    }
    Ok(fsum(values) / values.len() as f64)
}

/// Median (average of the two middle values for even lengths).
pub fn median(values: &[f64]) -> Result<f64, StatsError> {
    if values.is_empty() {
        return Err(StatsError(
            "median() requires at least one value".to_string(),
        ));
    }
    let mut ordered = values.to_vec();
    ordered.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = ordered.len();
    let mid = n / 2;
    if n % 2 == 1 {
        Ok(ordered[mid])
    } else {
        Ok(0.5 * (ordered[mid - 1] + ordered[mid]))
    }
}

/// Sample standard deviation (n - 1 denominator). Returns 0.0 for n < 2.
pub fn stdev(values: &[f64]) -> f64 {
    let n = values.len();
    if n < 2 {
        return 0.0;
    }
    let m = match mean(values) {
        Ok(m) => m,
        Err(_) => return 0.0,
    };
    let squares: Vec<f64> = values.iter().map(|v| (v - m) * (v - m)).collect();
    let variance = fsum(&squares) / (n - 1) as f64;
    variance.max(0.0).sqrt()
}

/// Linear-interpolation percentile of an already sorted slice (numpy `percentile` linear).
pub fn percentile_sorted(sorted_values: &[f64], q: f64) -> Result<f64, StatsError> {
    if sorted_values.is_empty() {
        return Err(StatsError(
            "percentile_sorted() requires at least one value".to_string(),
        ));
    }
    if !(0.0..=1.0).contains(&q) {
        return Err(StatsError("q must be between 0 and 1".to_string()));
    }
    let n = sorted_values.len();
    if n == 1 {
        return Ok(sorted_values[0]);
    }
    let pos = q * (n - 1) as f64;
    let lo = pos.floor();
    let hi = pos.ceil();
    let lo_i = lo as usize;
    let hi_i = hi as usize;
    if lo == hi {
        return Ok(sorted_values[lo_i]);
    }
    let frac = pos - lo;
    Ok(sorted_values[lo_i] * (1.0 - frac) + sorted_values[hi_i] * frac)
}

/// Average ranks (1-based); ties share the mean of their positions.
pub fn rankdata(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        values[a]
            .partial_cmp(&values[b])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut ranks = vec![0.0f64; n];
    let mut i = 0usize;
    while i < n {
        let mut j = i;
        while j + 1 < n && values[order[j + 1]] == values[order[i]] {
            j += 1;
        }
        let avg_rank = 0.5 * (i + j) as f64 + 1.0;
        for &idx in &order[i..=j] {
            ranks[idx] = avg_rank;
        }
        i = j + 1;
    }
    ranks
}

/// Pearson correlation coefficient; NaN when undefined (zero variance).
pub fn pearson(xs: &[f64], ys: &[f64]) -> Result<f64, StatsError> {
    let n = xs.len();
    if n != ys.len() {
        return Err(StatsError(
            "pearson() requires equal-length sequences".to_string(),
        ));
    }
    if n < 2 {
        return Ok(f64::NAN);
    }
    let mx = mean(xs)?;
    let my = mean(ys)?;
    let products: Vec<f64> = xs
        .iter()
        .zip(ys.iter())
        .map(|(x, y)| (x - mx) * (y - my))
        .collect();
    let sxy = fsum(&products);
    let xsq: Vec<f64> = xs.iter().map(|x| (x - mx) * (x - mx)).collect();
    let ysq: Vec<f64> = ys.iter().map(|y| (y - my) * (y - my)).collect();
    let sxx = fsum(&xsq);
    let syy = fsum(&ysq);
    if sxx <= 0.0 || syy <= 0.0 {
        return Ok(f64::NAN);
    }
    let r = sxy / (sxx * syy).sqrt();
    Ok(r.clamp(-1.0, 1.0))
}

/// Natural log of the gamma function (Lanczos approximation, g = 7, n = 9).
#[allow(clippy::excessive_precision)]
pub fn lgamma(x: f64) -> f64 {
    const COEFFS: [f64; 9] = [
        0.999_999_999_999_809_93,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_13,
        -176.615_029_162_140_59,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_571_6e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        // Reflection formula: Γ(x) Γ(1-x) = π / sin(πx)
        let pi = std::f64::consts::PI;
        return (pi / (pi * x).sin()).abs().ln() - lgamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = COEFFS[0];
    for (i, c) in COEFFS.iter().enumerate().skip(1) {
        a += c / (x + i as f64);
    }
    let t = x + 7.5;
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

fn betacf(a: f64, b: f64, x: f64) -> f64 {
    let max_iter = 300;
    let eps = 3e-14;
    let fpmin = 1e-300;
    let qab = a + b;
    let qap = a + 1.0;
    let qam = a - 1.0;
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < fpmin {
        d = fpmin;
    }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..=max_iter {
        let m2 = (2 * m) as f64;
        let mf = m as f64;
        let mut aa = mf * (b - mf) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d;
        if d.abs() < fpmin {
            d = fpmin;
        }
        c = 1.0 + aa / c;
        if c.abs() < fpmin {
            c = fpmin;
        }
        d = 1.0 / d;
        h *= d * c;
        aa = -(a + mf) * (qab + mf) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa * d;
        if d.abs() < fpmin {
            d = fpmin;
        }
        c = 1.0 + aa / c;
        if c.abs() < fpmin {
            c = fpmin;
        }
        d = 1.0 / d;
        let delta = d * c;
        h *= delta;
        if (delta - 1.0).abs() < eps {
            break;
        }
    }
    h
}

fn betai(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let ln_bt = lgamma(a + b) - lgamma(a) - lgamma(b) + a * x.ln() + b * (-x).ln_1p();
    let bt = ln_bt.exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        bt * betacf(a, b, x) / a
    } else {
        1.0 - bt * betacf(b, a, 1.0 - x) / b
    }
}

/// Two-sided p-value of Student's t distribution with `df` degrees of freedom.
pub fn student_t_two_sided_p(t: f64, df: i64) -> f64 {
    if df <= 0 {
        return f64::NAN;
    }
    if t.is_nan() {
        return f64::NAN;
    }
    if t.is_infinite() {
        return 0.0;
    }
    let df_f = df as f64;
    let x = df_f / (df_f + t * t);
    betai(df_f / 2.0, 0.5, x).clamp(0.0, 1.0)
}

/// Result of a paired t test.
#[derive(Debug, Clone, PartialEq)]
pub struct TTestResult {
    pub t_stat: Option<f64>,
    pub df: Option<i64>,
    pub t_p_value: Option<f64>,
}

/// Paired t statistic on per-target differences (``diffs = a - b``).
pub fn paired_t_test(diffs: &[f64]) -> TTestResult {
    let n = diffs.len();
    if n < 2 {
        return TTestResult {
            t_stat: None,
            df: None,
            t_p_value: None,
        };
    }
    let m = mean(diffs).unwrap_or(f64::NAN);
    let sd = stdev(diffs);
    let df = (n - 1) as i64;
    if sd == 0.0 {
        if m == 0.0 {
            return TTestResult {
                t_stat: Some(0.0),
                df: Some(df),
                t_p_value: Some(1.0),
            };
        }
        let t_stat = if m.is_sign_negative() {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
        return TTestResult {
            t_stat: Some(t_stat),
            df: Some(df),
            t_p_value: Some(0.0),
        };
    }
    let t_stat = m / (sd / (n as f64).sqrt());
    TTestResult {
        t_stat: Some(t_stat),
        df: Some(df),
        t_p_value: Some(student_t_two_sided_p(t_stat, df)),
    }
}

/// Spearman rank correlation and its two-sided p-value (t approximation).
pub fn spearman(xs: &[f64], ys: &[f64]) -> Result<(f64, f64), StatsError> {
    let n = xs.len();
    if n != ys.len() {
        return Err(StatsError(
            "spearman() requires equal-length sequences".to_string(),
        ));
    }
    if n < 3 {
        return Ok((f64::NAN, f64::NAN));
    }
    let rho = pearson(&rankdata(xs), &rankdata(ys))?;
    if rho.is_nan() {
        return Ok((f64::NAN, f64::NAN));
    }
    if rho.abs() >= 1.0 {
        return Ok((rho, 0.0));
    }
    let t_stat = rho * (((n - 2) as f64) / (1.0 - rho * rho)).sqrt();
    Ok((rho, student_t_two_sided_p(t_stat, (n - 2) as i64)))
}

/// CPython's Mersenne Twister (`random.Random(seed)`) with the exact `seed(int)` and
/// `random()` double construction.
pub struct PyRandom {
    mt: [u32; 624],
    index: usize,
}

impl PyRandom {
    pub fn new(seed: i64) -> Self {
        // CPython: key = little-endian 32-bit chunks of abs(seed); seed 0 -> [0].
        let mut n: u128 = seed.unsigned_abs() as u128;
        let mut key: Vec<u32> = Vec::new();
        while n > 0 {
            key.push((n & 0xffff_ffff) as u32);
            n >>= 32;
        }
        if key.is_empty() {
            key.push(0);
        }
        let mut rng = PyRandom {
            mt: [0u32; 624],
            index: 624,
        };
        rng.init_by_array(&key);
        rng
    }

    fn init_genrand(&mut self, s: u32) {
        self.mt[0] = s;
        for i in 1..624 {
            let prev = self.mt[i - 1];
            self.mt[i] = 1_812_433_253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(i as u32);
        }
        self.index = 624;
    }

    fn init_by_array(&mut self, key: &[u32]) {
        self.init_genrand(19650218);
        let mut i = 1usize;
        let mut j = 0usize;
        let mut k = 624.max(key.len());
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ ((prev ^ (prev >> 30)).wrapping_mul(1664525)))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= 624 {
                self.mt[0] = self.mt[623];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
            k -= 1;
        }
        for _ in 0..623 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ ((prev ^ (prev >> 30)).wrapping_mul(1566083941)))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= 624 {
                self.mt[0] = self.mt[623];
                i = 1;
            }
        }
        self.mt[0] = 0x8000_0000;
    }

    fn next_u32(&mut self) -> u32 {
        if self.index >= 624 {
            self.twist();
            self.index = 0;
        }
        let mut y = self.mt[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    fn twist(&mut self) {
        const N: usize = 624;
        const M: usize = 397;
        const MATRIX_A: u32 = 0x9908_b0df;
        const UPPER_MASK: u32 = 0x8000_0000;
        const LOWER_MASK: u32 = 0x7fff_ffff;
        for k in 0..N {
            let y = (self.mt[k] & UPPER_MASK) | (self.mt[(k + 1) % N] & LOWER_MASK);
            let mut value = self.mt[(k + M) % N] ^ (y >> 1);
            if y & 1 != 0 {
                value ^= MATRIX_A;
            }
            self.mt[k] = value;
        }
    }

    /// CPython `Random.random()`: 53-bit double in [0, 1).
    pub fn random(&mut self) -> f64 {
        let a = (self.next_u32() >> 5) as f64;
        let b = (self.next_u32() >> 6) as f64;
        (a * 67_108_864.0 + b) * (1.0 / 9_007_199_254_740_992.0)
    }
}

/// Result of the paired percentile bootstrap.
#[derive(Debug, Clone, PartialEq)]
pub struct BootstrapResult {
    pub n: usize,
    pub n_boot: usize,
    pub seed: i64,
    pub alpha: f64,
    pub mean_diff: f64,
    pub ci_low: f64,
    pub ci_high: f64,
    pub p_value: f64,
    pub boot_se: f64,
    pub prob_a_better: f64,
    pub significant: bool,
}

/// Percentile paired bootstrap for the mean of ``diffs`` (CPython-compatible RNG).
pub fn paired_bootstrap(
    diffs: &[f64],
    n_boot: usize,
    seed: i64,
    alpha: f64,
) -> Result<BootstrapResult, StatsError> {
    let n = diffs.len();
    if n == 0 {
        return Err(StatsError(
            "paired_bootstrap() requires at least one difference".to_string(),
        ));
    }
    if n_boot < 1 {
        return Err(StatsError("n_boot must be >= 1".to_string()));
    }
    if !(alpha > 0.0 && alpha < 1.0) {
        return Err(StatsError("alpha must be between 0 and 1".to_string()));
    }

    let mut rng = PyRandom::new(seed);
    let n_f = n as f64;
    let mut boot_means: Vec<f64> = Vec::with_capacity(n_boot);
    for _ in 0..n_boot {
        // One resample: n draws via `floor(random() * n)` summed with CPython 3.12's
        // Neumaier-compensated `sum()` (fused so the sample list is never materialised).
        let mut f_result = 0.0f64;
        let mut c_sum = 0.0f64;
        let mut started = false;
        for _ in 0..n {
            let x = diffs[(rng.random() * n_f).floor() as usize];
            if !started {
                f_result = x;
                started = true;
                continue;
            }
            let t = f_result + x;
            if f_result.abs() >= x.abs() {
                c_sum += (f_result - t) + x;
            } else {
                c_sum += (x - t) + f_result;
            }
            f_result = t;
        }
        boot_means.push((f_result + c_sum) / n_f);
    }
    boot_means.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let observed = mean(diffs)?;
    let ci_low = percentile_sorted(&boot_means, alpha / 2.0)?;
    let ci_high = percentile_sorted(&boot_means, 1.0 - alpha / 2.0)?;

    let n_le_zero = boot_means.partition_point(|v| *v <= 0.0);
    let n_ge_zero = n_boot - boot_means.partition_point(|v| *v < 0.0);
    let p_value = (2.0
        * f64::min(
            (1 + n_le_zero) as f64 / (n_boot + 1) as f64,
            (1 + n_ge_zero) as f64 / (n_boot + 1) as f64,
        ))
    .min(1.0);

    let n_gt_zero = n_boot - boot_means.partition_point(|v| *v <= 0.0);
    let significant = p_value < alpha;
    Ok(BootstrapResult {
        n,
        n_boot,
        seed,
        alpha,
        mean_diff: observed,
        ci_low,
        ci_high,
        p_value,
        boot_se: stdev(&boot_means),
        prob_a_better: n_gt_zero as f64 / n_boot as f64,
        significant,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mean_median_stdev_basics() {
        let values = [0.1, 0.2, 0.3, 0.4];
        assert!((mean(&values).unwrap() - 0.25).abs() < 1e-15);
        assert!((median(&values).unwrap() - 0.25).abs() < 1e-15);
        assert!((median(&[3.0, 1.0, 2.0]).unwrap() - 2.0).abs() < 1e-15);
        assert!((stdev(&values) - 0.12909944487358055).abs() < 1e-15);
        assert_eq!(stdev(&[1.0]), 0.0);
        assert!(mean(&[]).is_err());
        assert!(median(&[]).is_err());
    }

    #[test]
    fn percentile_matches_numpy_linear() {
        let data = [1.0, 2.0, 3.0, 4.0];
        assert!((percentile_sorted(&data, 0.25).unwrap() - 1.75).abs() < 1e-15);
        assert!((percentile_sorted(&data, 0.5).unwrap() - 2.5).abs() < 1e-15);
        assert!((percentile_sorted(&data, 0.75).unwrap() - 3.25).abs() < 1e-15);
        assert!((percentile_sorted(&data, 0.0).unwrap() - 1.0).abs() < 1e-15);
        assert!((percentile_sorted(&data, 1.0).unwrap() - 4.0).abs() < 1e-15);
        assert!((percentile_sorted(&[7.0], 0.1).unwrap() - 7.0).abs() < 1e-15);
        assert!(percentile_sorted(&[], 0.5).is_err());
        assert!(percentile_sorted(&data, 1.5).is_err());
    }

    #[test]
    fn rankdata_handles_ties() {
        assert_eq!(
            rankdata(&[10.0, 20.0, 20.0, 30.0]),
            vec![1.0, 2.5, 2.5, 4.0]
        );
        assert_eq!(rankdata(&[3.0, 1.0, 2.0]), vec![3.0, 1.0, 2.0]);
    }

    #[test]
    fn pearson_and_spearman_reference_values() {
        assert!((pearson(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]).unwrap() - 1.0).abs() < 1e-15);
        assert!((pearson(&[1.0, 2.0, 3.0], &[6.0, 4.0, 2.0]).unwrap() + 1.0).abs() < 1e-15);
        assert!(pearson(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0])
            .unwrap()
            .is_nan());

        let (rho, p) = spearman(
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
            &[2.0, 1.0, 4.0, 3.0, 6.0, 5.0, 8.0, 7.0],
        )
        .unwrap();
        assert!((rho - 0.9047619047619048).abs() < 1e-12);
        assert!((p - 0.002008275505429469).abs() / 0.002008275505429469 < 1e-6);

        let (rho_t, p_t) = spearman(
            &[1.0, 2.0, 2.0, 3.0, 4.0, 5.0, 5.0, 6.0],
            &[1.0, 3.0, 2.0, 4.0, 4.0, 6.0, 5.0, 8.0],
        )
        .unwrap();
        assert!((rho_t - 0.9818362138701556).abs() < 1e-12);
        assert!((p_t - 1.4778281813657986e-05).abs() / 1.4778281813657986e-05 < 1e-6);
    }

    #[test]
    fn student_t_two_sided_p_reference_values() {
        let check = |t: f64, df: i64, expected: f64, rel: f64| {
            let got = student_t_two_sided_p(t, df);
            assert!(
                (got - expected).abs() / expected.abs().max(1e-300) < rel,
                "t={} df={} got={} expected={}",
                t,
                df,
                got,
                expected
            );
        };
        check(2.0, 10, 0.07338803477074037, 1e-9);
        check(1.0, 1, 0.5, 1e-9);
        check(2.228, 10, 0.05001177181711132, 1e-9);
        check(-5.481, 116, 2.4997559241685717e-07, 1e-9);
        assert!((student_t_two_sided_p(0.0, 5) - 1.0).abs() < 1e-12);
        assert_eq!(student_t_two_sided_p(f64::INFINITY, 5), 0.0);
        assert!(student_t_two_sided_p(1.0, 0).is_nan());
    }

    #[test]
    fn paired_t_test_cases() {
        let diffs = [-0.05, -0.02, -0.04, 0.01, -0.03];
        let result = paired_t_test(&diffs);
        assert_eq!(result.df, Some(4));
        let expected = mean(&diffs).unwrap() / (stdev(&diffs) / 5.0f64.sqrt());
        assert!((result.t_stat.unwrap() - expected).abs() < 1e-12);
        let p = result.t_p_value.unwrap();
        assert!((0.0..=1.0).contains(&p));

        let constant = paired_t_test(&[0.02, 0.02, 0.02]);
        assert_eq!(constant.t_stat, Some(f64::INFINITY));
        assert_eq!(constant.t_p_value, Some(0.0));
        let zero = paired_t_test(&[0.0, 0.0, 0.0]);
        assert_eq!(zero.t_stat, Some(0.0));
        assert_eq!(zero.t_p_value, Some(1.0));
        assert!(paired_t_test(&[0.1]).t_stat.is_none());
    }

    #[test]
    fn mersenne_twister_matches_cpython_reference() {
        let mut rng = PyRandom::new(42);
        let got: Vec<f64> = (0..4).map(|_| rng.random()).collect();
        let expected = [
            0.6394267984578837,
            0.025010755222666936,
            0.27502931836911926,
            0.22321073814882275,
        ];
        assert_eq!(got, expected);
        assert_eq!(PyRandom::new(-7).random(), 0.32383276483316237);
        assert_eq!(PyRandom::new(0).random(), 0.8444218515250481);
        assert_eq!(
            PyRandom::new((1i64 << 40) + 3).random(),
            0.21978710637116716
        );
    }

    #[test]
    fn neumaier_sum_and_fsum_match_python() {
        let values = [0.1, 0.2, 0.3, 0.4, 0.5];
        assert_eq!(py_sum(&values), 1.5);
        // Reference: Python 3.12 sum([-0.05, ...]) == fsum in this case
        let diffs = [-0.05, -0.01, -0.08, 0.02, -0.04];
        assert_eq!(py_sum(&diffs), fsum(&diffs));
    }

    #[test]
    fn paired_bootstrap_is_reproducible_with_seed() {
        let mut diffs = vec![
            -0.05, -0.01, -0.08, 0.02, -0.04, -0.07, 0.01, -0.03, -0.06, -0.02,
        ];
        let base = diffs.clone();
        for _ in 0..4 {
            diffs.extend(base.iter().copied());
        }
        let first = paired_bootstrap(&diffs, 2000, 7, 0.05).unwrap();
        let second = paired_bootstrap(&diffs, 2000, 7, 0.05).unwrap();
        assert_eq!(first, second);
        let other = paired_bootstrap(&diffs, 2000, 8, 0.05).unwrap();
        assert!(other.ci_low != first.ci_low || other.ci_high != first.ci_high);
        assert!((other.mean_diff - first.mean_diff).abs() < 1e-15);
    }

    #[test]
    fn paired_bootstrap_ci_brackets_mean_and_has_expected_width() {
        let base = [
            -0.05, -0.01, -0.08, 0.02, -0.04, -0.07, 0.01, -0.03, -0.06, -0.02,
        ];
        let mut diffs = Vec::new();
        for _ in 0..30 {
            diffs.extend(base.iter().copied());
        }
        let result = paired_bootstrap(&diffs, 5000, 42, 0.05).unwrap();
        assert!(result.ci_low < result.mean_diff && result.mean_diff < result.ci_high);
        let se_normal = stdev(&diffs) / (diffs.len() as f64).sqrt();
        let half_width = (result.ci_high - result.ci_low) / 2.0;
        assert!((half_width - 1.96 * se_normal).abs() / (1.96 * se_normal) < 0.15);
        assert!((result.boot_se - se_normal).abs() / se_normal < 0.15);
        assert!((0.0..=1.0).contains(&result.p_value));
    }

    #[test]
    fn paired_bootstrap_p_value_and_sign_symmetry() {
        let positive: Vec<f64> = (0..40).map(|i| 0.05 + 0.001 * i as f64).collect();
        let res_pos = paired_bootstrap(&positive, 2000, 3, 0.05).unwrap();
        let negative: Vec<f64> = positive.iter().map(|v| -v).collect();
        let res_neg = paired_bootstrap(&negative, 2000, 3, 0.05).unwrap();
        assert!((res_pos.p_value - 2.0 / 2001.0).abs() < 1e-15);
        assert!((res_pos.p_value - res_neg.p_value).abs() < 1e-15);
        assert!(res_pos.significant);
        assert_eq!(res_pos.prob_a_better, 1.0);
        assert_eq!(res_neg.prob_a_better, 0.0);
        assert!(res_neg.ci_high < 0.0 && res_pos.ci_low > 0.0);
    }

    #[test]
    fn paired_bootstrap_null_effect_is_not_significant() {
        let base = [
            0.01, -0.01, 0.02, -0.02, 0.0, 0.005, -0.005, 0.015, -0.015, 0.0,
        ];
        let mut diffs = Vec::new();
        for _ in 0..4 {
            diffs.extend(base.iter().copied());
        }
        let result = paired_bootstrap(&diffs, 3000, 11, 0.05).unwrap();
        assert!(result.p_value > 0.05);
        assert!(!result.significant);
        assert!(result.ci_low < 0.0 && result.ci_high > 0.0);
    }

    #[test]
    fn paired_bootstrap_all_zero_and_single_value() {
        let zeros = paired_bootstrap(&[0.0, 0.0, 0.0], 200, 1, 0.05).unwrap();
        assert_eq!(zeros.ci_low, 0.0);
        assert_eq!(zeros.ci_high, 0.0);
        assert!((zeros.p_value - 1.0).abs() < 1e-15);
        assert_eq!(zeros.boot_se, 0.0);

        let single = paired_bootstrap(&[0.123], 200, 1, 0.05).unwrap();
        assert!((single.ci_low - 0.123).abs() < 1e-12);
        assert!((single.ci_high - 0.123).abs() < 1e-12);
        assert!(single.p_value > 0.0 && single.p_value <= 1.0);
    }

    #[test]
    fn paired_bootstrap_validates_arguments() {
        assert!(paired_bootstrap(&[], 100, 1, 0.05).is_err());
        assert!(paired_bootstrap(&[0.1], 0, 1, 0.05).is_err());
        assert!(paired_bootstrap(&[0.1], 100, 1, 0.0).is_err());
    }
}
