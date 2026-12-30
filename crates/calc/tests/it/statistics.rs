//! 元: elecxzy `utils/calc/statistics.test.ts`。

use calc::{Metric, Statistics, number};
use proptest::prelude::*;

use crate::assert_close;

const SAMPLE: [f64; 8] = [2., 4., 4., 4., 5., 5., 7., 9.];

fn stats(values: &[f64]) -> Statistics {
    Statistics::of(values).expect("numbers")
}

#[test]
fn a_known_sample_matches_the_spreadsheet() {
    let s = stats(&SAMPLE);
    assert_eq!((s.count, s.sum, s.mean, s.median), (8, 40., 5., 4.5));
    assert_eq!((s.min, s.max, s.q1, s.q3), (2., 9., 4., 5.5));
    assert_eq!((s.population_variance, s.population_stdev), (4., 2.));
    assert_eq!((s.product, s.mode), (201_600., Some(4.)));
    assert_close(s.variance, 32. / 7., 1e-12);
    assert_close(s.stdev, 2.138_089_935, 1e-9);
}

#[test]
fn decimals_and_negatives_are_summarized() {
    let s = stats(&[1.5, 2.5, 3.5]);
    assert_eq!((s.sum, s.mean, s.median), (7.5, 2.5, 2.5));
    assert_close(s.population_variance, 2. / 3., 1e-12);
    let s = stats(&[-10., 0., 10.]);
    assert_eq!((s.sum, s.mean, s.median, s.min, s.max), (0., 0., 0., -10., 10.));
    assert_close(s.population_variance, 200. / 3., 1e-12);
    let s = stats(&[-1., -5., -3.]);
    assert_eq!((s.min, s.max), (-5., -1.));
    assert_eq!(Metric::Range.of(&s), Ok(4.));
    for (values, product) in [
        (&[2., 3., 4.][..], 24.),
        (&[1.5, 2.], 3.),
        (&[5., 0., 3.], 0.),
        (&[-2., 3.], -6.),
        (&[-2., -3.], 6.),
    ] {
        assert_eq!(stats(values).product, product, "{values:?}");
    }
}

#[test]
fn quartiles_are_interpolated_and_order_does_not_matter() {
    let s = stats(&[4., 1., 3., 2.]);
    assert_eq!((s.q1, s.median, s.q3), (1.75, 2.5, 3.25));
    assert_eq!(s, stats(&[1., 2., 3., 4.]));
}

#[test]
fn one_number_has_no_spread_and_none_has_no_statistics() {
    let s = stats(&[42.]);
    assert_eq!((s.mean, s.median, s.variance, s.population_variance), (42., 42., 0., 0.));
    assert_eq!((s.q1, s.q3, s.mode), (42., 42., None));
    assert_eq!(Statistics::of(&[]), None);
}

#[test]
fn the_mode_is_the_first_of_the_most_frequent() {
    assert_eq!(stats(&[2., 2., 1., 1.]).mode, Some(2.));
    assert_eq!(stats(&[1., 1., 2., 2.]).mode, Some(1.));
    assert_eq!(stats(&[1., 2., 2., 3.]).mode, Some(2.));
    assert_eq!(stats(&[1.5, 1.5, 2.]).mode, Some(1.5));
    assert_eq!(stats(&[1., 2., 3.]).mode, None);
    assert_eq!(stats(&[0., -0., 1.]).mode, Some(0.));
}

#[test]
fn a_small_spread_on_large_numbers_survives() {
    let s = stats(&[1_000_000_001., 1_000_000_002., 1_000_000_003.]);
    assert_close(s.variance, 1., 1e-9);
    assert_close(s.population_variance, 2. / 3., 1e-9);
    let same = stats(&[2.5, 2.5, 2.5]);
    assert_eq!((same.variance, same.stdev), (0., 0.));
}

/// 2 乗すると 0 や無限大になる大きさでも、ばらつきはある。
#[test]
fn the_deviation_does_not_depend_on_the_scale() {
    for scale in [1e-300, 1e-200, 1., 1e200, 1e300] {
        let s = stats(&[1. * scale, 3. * scale]);
        assert_close(s.stdev / scale, 2f64.sqrt(), 1e-12);
        assert_close(s.population_stdev / scale, 1., 1e-12);
    }
}

#[test]
fn a_product_out_of_range_is_refused() {
    assert_eq!(Metric::Product.of(&stats(&[1e300, 1e300])), Err("the product is too large to be exact"));
    assert!(Metric::Product.of(&stats(&[-1e300, 1e300])).is_err());
    assert_eq!(Metric::Product.of(&stats(&[1e-300, 1e-300])), Ok(0.));
}

#[test]
fn the_summary_is_one_grouped_line() {
    assert_eq!(stats(&[100., 250., 700.]).summary(), "Sum: 1,050 (3 numbers, mean 350)");
    assert_eq!(stats(&[1e6, 3e6]).summary(), "Sum: 4,000,000 (2 numbers, mean 2,000,000)");
}

#[test]
fn the_report_lines_up_plain_values() {
    let report = stats(&SAMPLE).report();
    let expected = "\
Count                       8
Sum                         40
Mean                        5
Median                      4.5
Min                         2
Max                         9
Range                       7
Variance (sample)           4.57142857143
Std deviation (sample)      2.1380899353
Variance (population)       4
Std deviation (population)  2
Q1 (25%)                    4
Q3 (75%)                    5.5
Mode                        4
";
    assert_eq!(report, expected);
    let single = stats(&[1234.]).report();
    assert!(single.contains("Variance (sample)           -\n"), "{single}");
    assert!(single.contains("Mode                        -\n"), "{single}");
    assert!(!single.contains(','));
}

#[test]
fn every_row_of_the_report_agrees_with_its_metric() {
    let s = stats(&SAMPLE);
    let report = s.report();
    let mut rows = report.lines();
    for metric in Metric::ALL.iter().filter(|m| m.row().is_some()) {
        let row = rows.next().expect("row");
        assert!(row.starts_with(metric.row().expect("value")), "{row}");
        assert!(row.ends_with(&format!("  {}", number(metric.of(&s).expect("value")))), "{row}");
    }
    assert_eq!(rows.next(), None);
}

fn values() -> impl Strategy<Value = Vec<f64>> {
    prop::collection::vec(-1e6..1e6, 1..40)
}

proptest! {
    #[test]
    fn the_figures_keep_their_order(values in values()) {
        let s = stats(&values);
        prop_assert!(s.min <= s.q1 && s.q1 <= s.median && s.median <= s.q3 && s.q3 <= s.max);
        prop_assert!(s.min - 1e-9 <= s.mean && s.mean <= s.max + 1e-9);
        prop_assert!(s.population_variance >= 0. && s.variance >= s.population_variance);
        prop_assert_eq!(s.max, values.iter().copied().fold(f64::MIN, f64::max));
    }

    #[test]
    fn shifting_and_scaling_change_only_what_they_should(values in values(), by in -20i32..20) {
        let by = f64::from(by);
        let (s, shifted, scaled) = (
            stats(&values),
            stats(&values.iter().map(|v| v + by).collect::<Vec<_>>()),
            stats(&values.iter().map(|v| v * by).collect::<Vec<_>>()),
        );
        assert_close(shifted.stdev, s.stdev, 1e-6);
        assert_close(shifted.mean, s.mean + by, 1e-6);
        assert_close(scaled.sum, s.sum * by, 1e-5);
        assert_close(scaled.stdev, s.stdev * by.abs(), 1e-6);
    }

    #[test]
    fn the_mode_appears_most_often(values in prop::collection::vec((0i32..7).prop_map(f64::from), 1..25)) {
        let count = |v: f64| values.iter().filter(|x| **x == v).count();
        let most = values.iter().map(|v| count(*v)).max().expect("value");
        let first = values.iter().copied().find(|v| count(*v) == most);
        prop_assert_eq!(stats(&values).mode, first.filter(|_| most > 1));
    }
}

#[test]
fn values_near_the_limit_do_not_overflow_on_the_way() {
    let spread = stats(&[-1e308, 1e308]);
    assert_eq!((spread.mean, spread.median, spread.q1, spread.q3), (0., 0., -5e307, 5e307));
    assert_eq!(Metric::Range.of(&spread), Err("the numbers are too large"));
    let same = stats(&[1e308, 1e308]);
    assert_eq!((same.mean, same.median), (1e308, 1e308));
    assert_eq!(Metric::Sum.of(&same), Err("the numbers are too large"));
    assert_eq!(same.summary(), "Sum: too large (2 numbers, mean 1e+308)");
    assert!(!spread.report().contains("Inf") && !spread.report().contains("NaN"), "{}", spread.report());
}
