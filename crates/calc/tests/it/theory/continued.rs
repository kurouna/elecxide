//! 元: elecxzy `utils/calc/continued.test.ts` と `mathkit.test.ts` の分数。

use std::f64::consts::{E, PI, SQRT_2};

use calc::{ContinuedFraction, to_fraction};
use proptest::prelude::*;

use crate::assert_close;

fn value(terms: &[f64]) -> f64 {
    terms.iter().rev().copied().reduce(|below, term| term + 1. / below).unwrap_or(0.)
}

#[test]
fn known_numbers_expand_as_expected() {
    assert_eq!(ContinuedFraction::of(PI).terms[..5], [3., 7., 15., 1., 292.]);
    assert_eq!(ContinuedFraction::of(SQRT_2).terms[..6], [1., 2., 2., 2., 2., 2.]);
    assert_eq!(ContinuedFraction::of(E).terms[..9], [2., 1., 2., 1., 1., 4., 1., 1., 6.]);
    let convergents: Vec<_> =
        ContinuedFraction::of(PI).convergents.iter().map(|(p, q)| format!("{p}/{q}")).collect();
    assert_eq!(convergents[..4], ["3/1", "22/7", "333/106", "355/113"]);
}

#[test]
fn a_rational_number_ends_and_others_are_cut() {
    assert_eq!(ContinuedFraction::of(0.5).to_string(), "[0; 2]");
    assert_eq!(ContinuedFraction::of(7.).to_string(), "[7]");
    assert!(ContinuedFraction::of(PI).to_string().starts_with("[3; 7, 15, 1, 292, "));
    assert!(ContinuedFraction::of(PI).to_string().ends_with(", …]"));
    assert!(ContinuedFraction::of(SQRT_2).to_string().starts_with("[1; 2, 2, 2, "));
    for value in [f64::INFINITY, f64::NAN] {
        assert!(ContinuedFraction::of(value).terms.is_empty());
    }
}

#[test]
fn decimals_become_the_simplest_fraction() {
    for (value, fraction) in [
        (0.5, (1., 2.)),
        (0.25, (1., 4.)),
        (1. / 3., (1., 3.)),
        (2. / 7., (2., 7.)),
        (-0.75, (-3., 4.)),
        (3.1, (31., 10.)),
        (5., (5., 1.)),
        (0., (0., 1.)),
    ] {
        assert_eq!(to_fraction(value), Some(fraction));
    }
    for value in [f64::NAN, f64::INFINITY] {
        assert_eq!(to_fraction(value), None, "{value}");
    }
    let (p, q) = to_fraction(PI).expect("fraction");
    assert!(q <= 100_000. && (p / q - PI).abs() < 1e-9);
}

proptest! {
    #[test]
    fn an_expansion_folds_back(n in -10_000..10_000, d in 1..1000) {
        let x = f64::from(n) / f64::from(d);
        let expanded = ContinuedFraction::of(x);
        let (p, q) = *expanded.convergents.last().expect("fraction");
        assert_close(value(&expanded.terms), p / q, 1e-9);
        // 打ち切ったものは、分母の 2 乗に反比例する差が残る
        assert_close(p / q, x, if expanded.is_exact { 1e-9 } else { 1e-9 + 1. / (q * q) });
        if let Some((p, q)) = to_fraction(x) {
            assert_close(p / q, x, 1e-9);
        }
    }

    #[test]
    fn each_convergent_is_closer(x in 0.001..1000.) {
        let expanded = ContinuedFraction::of(x);
        let errors: Vec<_> = expanded.convergents.iter().map(|(p, q)| (p / q - x).abs()).collect();
        prop_assert!(errors.windows(2).all(|w| w[1] <= w[0] + 1e-12), "{errors:?}");
    }
}
