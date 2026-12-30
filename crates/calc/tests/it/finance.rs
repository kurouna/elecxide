//! 元: elecxzy `utils/calc/finance.test.ts`。

use calc::{loan, max_drawdown, returns, volatility};
use proptest::prelude::*;

use crate::assert_close;

const TOO_FEW: &str = "at least two prices are needed";
const NOT_POSITIVE: &str = "prices must all be greater than zero";

#[test]
fn returns_compound_over_the_periods() {
    let r = returns(&[100., 150., 75.]).expect("prices");
    assert_eq!(r.periods, 2);
    assert_close(r.total, -0.25, 1e-12);
    assert_close(r.per_period, 0.75f64.sqrt() - 1., 1e-12);
    assert_eq!(
        returns(&[100., 110., 121.]).expect("prices").to_string(),
        "Return: 21% over 2 periods (10% per period)"
    );
}

#[test]
fn every_series_needs_two_positive_prices() {
    assert_eq!(returns(&[100.]), Err(TOO_FEW.into()));
    assert_eq!(volatility(&[100.]), Err(TOO_FEW.into()));
    assert_eq!(max_drawdown(&[100.]), Err(TOO_FEW.into()));
    assert_eq!(returns(&[100., 110.]).map(|r| r.periods), Ok(1));
    assert_eq!(returns(&[200., 100.]).map(|r| r.total), Ok(-0.5));
    assert_eq!(returns(&[100., 0.]), Err(NOT_POSITIVE.into()));
    assert_eq!(volatility(&[-1., 100.]), Err(NOT_POSITIVE.into()));
    assert_eq!(max_drawdown(&[-1., 100.]), Err(NOT_POSITIVE.into()));
    let three = "at least three prices are needed for a volatility";
    assert_eq!(volatility(&[100., 110.]), Err(three.into()));
}

#[test]
fn volatility_measures_the_swing() {
    assert_close(volatility(&[100., 110., 121., 133.1]).expect("prices"), 0., 1e-9);
    assert!(volatility(&[100., 130., 90., 140.]) > volatility(&[100., 101., 102., 103.]));
}

#[test]
fn the_deepest_fall_is_from_the_highest_so_far() {
    for (prices, peak, trough) in [
        (&[100., 120., 60., 80.][..], (1, 120.), (2, 60.)),
        (&[100., 50., 200., 150.], (0, 100.), (1, 50.)),
        (&[100., 90., 200., 100.], (2, 200.), (3, 100.)),
        (&[100., 120., 60., 300., 280.], (1, 120.), (2, 60.)),
    ] {
        let d = max_drawdown(prices).expect("prices");
        assert_eq!((d.depth, d.peak, d.trough), (0.5, peak, trough), "{prices:?}");
    }
    assert_eq!(max_drawdown(&[1., 2., 3.]).expect("prices").depth, 0.);
}

#[test]
fn a_loan_is_repaid_in_equal_parts_rounded_up() {
    let l = loan(30_000_000., 1., 35.).expect("loan");
    assert_eq!((l.months, l.monthly, l.interest), (420, 84_686., 5_568_120.));
    let even = loan(1_200_000., 0., 10.).expect("loan");
    assert_eq!((even.monthly, even.interest), (10_000., 0.));
    let free = loan(1_000_000., 0., 3.).expect("loan");
    assert_eq!(free.monthly, 27_778.);
    assert!(free.total >= 1_000_000.);
    let month = loan(120_000., 0., 1. / 12.).expect("loan");
    assert_eq!((month.months, month.monthly), (1, 120_000.));
    assert_eq!(loan(120_000., 0., 1. / 24.).expect("loan").months, 1);
}

#[test]
fn impossible_loans_are_refused() {
    for (principal, rate, years, reason) in [
        (0., 1., 35., "the principal must be greater than zero"),
        (1000., -1., 35., "the interest rate must not be negative"),
        (1000., 1., 0., "the term must be greater than zero"),
        (1000., 1., 1. / 48., "the term must cover at least one month"),
        (1e308, 1e10, 100., "the numbers are too large to compute a payment"),
    ] {
        assert_eq!(loan(principal, rate, years), Err(reason.into()));
    }
}

fn prices() -> impl Strategy<Value = Vec<f64>> {
    prop::collection::vec((1..100_000).prop_map(f64::from), 2..30)
}

proptest! {
    #[test]
    fn the_return_per_period_grows_to_the_total(prices in prices()) {
        let r = returns(&prices).expect("prices");
        let grown = (1. + r.per_period).powi(r.periods as i32) - 1.;
        assert_close(grown, r.total, 1e-6 * (1. + r.total.abs()));
    }

    #[test]
    fn a_fall_never_reaches_everything(prices in prices()) {
        let d = max_drawdown(&prices).expect("prices");
        prop_assert!((0. ..1.).contains(&d.depth) && d.peak.0 <= d.trough.0);
    }

    #[test]
    fn a_higher_rate_never_costs_less(principal in 100_000..100_000_000, rate in 0..15, years in 1..50) {
        let monthly = |rate: i32| loan(f64::from(principal), f64::from(rate), f64::from(years)).expect("loan");
        prop_assert!(monthly(rate).interest >= 0.);
        prop_assert!(monthly(rate + 1).monthly >= monthly(rate).monthly);
    }
}

#[test]
fn a_rate_beyond_the_limit_is_refused() {
    let too_large = "the numbers are too large";
    assert_eq!(returns(&[1e-308, 1e308]).expect_err("too large"), too_large);
    assert_eq!(volatility(&[1e-308, 1e308, 1e-308]).expect_err("too large"), too_large);
}

/// 月の利率を 1 に足すと消えるほど小さくても、割り算の相手は 0 にならない。
#[test]
fn a_tiny_rate_is_almost_no_interest() {
    let loan = loan(1200., 1e-15, 1.).expect("loan");
    assert_eq!((loan.monthly, loan.months), (100., 12));
}
