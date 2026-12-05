//! Scale-independent regression checks, modelled on rust-analyzer's `assert_linear`:
//! https://github.com/rust-lang/rust-analyzer/blob/master/crates/test-utils/src/assert_linear.rs

use std::time::Duration;

#[derive(Debug)]
struct LinearFit {
    intercept: f64,
    rmse: f64,
    max_error: f64,
}

impl LinearFit {
    fn accepts(&self) -> bool {
        self.rmse < 0.05 && self.max_error < 0.1 && self.intercept > -0.1
    }
}

fn fit(samples: &[(usize, Duration)]) -> LinearFit {
    let max_n = samples.iter().map(|&(n, _)| n).max().expect("samples");
    let max_elapsed = samples
        .iter()
        .map(|&(_, elapsed)| elapsed.as_secs_f64())
        .fold(0.0, f64::max);
    // Keep the origin at n=0 so a negative intercept still exposes superlinear growth.
    let points: Vec<_> = samples
        .iter()
        .map(|&(n, elapsed)| {
            (
                n as f64 / (max_n as f64 + 1.0),
                elapsed.as_secs_f64() / max_elapsed,
            )
        })
        .collect();
    let count = points.len() as f64;
    let mean_x = points.iter().map(|&(x, _)| x).sum::<f64>() / count;
    let mean_y = points.iter().map(|&(_, y)| y).sum::<f64>() / count;
    let covariance = points
        .iter()
        .map(|&(x, y)| (x - mean_x) * (y - mean_y))
        .sum::<f64>();
    let variance = points
        .iter()
        .map(|&(x, _)| (x - mean_x).powi(2))
        .sum::<f64>();
    let slope = covariance / variance;
    let intercept = mean_y - slope * mean_x;
    let mut squared_error = 0.0;
    let mut max_error = 0.0_f64;
    for (x, y) in points {
        let error = (y - (intercept + slope * x)).abs();
        squared_error += error * error;
        max_error = max_error.max(error);
    }
    LinearFit {
        intercept,
        rmse: (squared_error / count).sqrt(),
        max_error,
    }
}

#[expect(
    clippy::panic,
    reason = "an assertion helper: failing the calling test is its job"
)]
pub(crate) fn assert_linear<const N: usize>(
    operations: [&str; N],
    sizes: &[usize],
    mut measure: impl FnMut(usize) -> [Duration; N],
) {
    assert!(N > 0 && sizes.len() >= 3 && sizes[0] > 0);
    assert!(sizes.windows(2).all(|pair| pair[0] < pair[1]));
    for round in 1..=4 {
        let measurements: Vec<_> = sizes.iter().map(|&n| (n, measure(n))).collect();
        let mut all_linear = true;
        for (index, operation) in operations.iter().enumerate() {
            let samples: Vec<_> = measurements
                .iter()
                .map(|&(n, elapsed)| (n, elapsed[index]))
                .collect();
            let fit = fit(&samples);
            if !fit.accepts() {
                all_linear = false;
                #[expect(
                    clippy::print_stderr,
                    reason = "a rejected round is retried; its samples explain a later failure"
                )]
                {
                    eprintln!("{operation}, round {round}: {fit:?}; samples={samples:?}");
                }
            }
        }
        if all_linear {
            return;
        }
    }
    panic!("nonlinear growth in {operations:?} in all four measurement rounds");
}

/// Estimates uncontended cost from the minimum of ten samples after warm-up.
/// Contention only adds time, so the minimum is closest to the true cost; the median
/// retains size-dependent scheduling delays that can distort a linear fit.
pub(crate) fn min_elapsed(mut measure: impl FnMut() -> Duration) -> Duration {
    measure(); // Warm caches before comparing sizes.
    let mut best = measure();
    for _ in 1..10 {
        best = best.min(measure());
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    const SIZES: [usize; 4] = [1_000, 2_000, 5_000, 10_000];

    #[test]
    fn minimum_excludes_warmup_and_samples_ten_times() {
        let mut samples = [0, 100, 90, 80, 70, 60, 50, 40, 30, 20, 10].into_iter();
        let elapsed = min_elapsed(|| {
            Duration::from_millis(samples.next().expect("one warm-up and ten samples"))
        });
        assert_eq!(elapsed, Duration::from_millis(10));
        assert!(samples.next().is_none());
    }

    #[test]
    fn accepts_linear_and_constant_costs_at_different_timer_scales() {
        for scale in [1, 1_000, 1_000_000] {
            let mut calls = 0;
            assert_linear(["linear", "constant"], &SIZES, |n| {
                calls += 1;
                [
                    Duration::from_nanos((n as u64 * 2 + 750) * scale),
                    Duration::from_nanos(500 * scale),
                ]
            });
            assert_eq!(calls, SIZES.len());
        }
    }

    #[test]
    fn quadratic_cost_in_either_operation_fails_all_four_rounds() {
        for quadratic_index in 0..2 {
            let mut calls = 0;
            let result = catch_unwind(AssertUnwindSafe(|| {
                assert_linear(["first", "second"], &SIZES, |n| {
                    calls += 1;
                    let mut elapsed = [Duration::from_nanos(n as u64); 2];
                    elapsed[quadratic_index] = Duration::from_nanos((n * n) as u64);
                    elapsed
                });
            }));
            assert!(result.is_err());
            assert_eq!(calls, 4 * SIZES.len());
        }
    }

    #[test]
    fn retries_complete_measurements_and_accepts_the_fourth_round() {
        let mut calls = 0;
        assert_linear(["noisy"], &SIZES, |n| {
            let round = calls / SIZES.len();
            calls += 1;
            [Duration::from_nanos(if round < 3 {
                (n * n) as u64
            } else {
                n as u64
            })]
        });
        assert_eq!(calls, 4 * SIZES.len());
    }

    #[test]
    fn rejects_implausible_intercepts_and_unmeasurable_operations() {
        let negative_intercept: Vec<_> = SIZES
            .iter()
            .map(|&n| (n, Duration::from_nanos(n as u64 - 950)))
            .collect();
        let fit = fit(&negative_intercept);
        assert!(fit.rmse < 0.05 && fit.max_error < 0.1);
        assert!(!fit.accepts());
        assert!(!super::fit(&SIZES.map(|n| (n, Duration::ZERO))).accepts());
    }
}
