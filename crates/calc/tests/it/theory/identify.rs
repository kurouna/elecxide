//! 元: elecxzy `utils/calc/identify.test.ts`。

use std::f64::consts::{E, LN_2, PI, SQRT_2};

use calc::{evaluate, identify};
use proptest::prelude::*;

#[test]
fn a_decimal_reveals_its_closed_form() {
    for (value, form) in [
        ("1.6180339887", "phi"),
        ("2.718281828", "e"),
        ("0.5772156649", "gamma"),
        ("3.14159265359", "pi"),
        ("0.7853981634", "pi/4"),
        ("1.0471975512", "pi/3"),
        ("4.71238898038", "3*pi/2"),
        ("1.644934067", "pi^2/6"),
        ("1.414213562", "sqrt(2)"),
        ("2.449489743", "sqrt(6)"),
        ("1.259921049", "2^(1/3)"),
        ("0.6931471806", "ln(2)"),
        ("2.302585093", "ln(10)"),
        ("0.3333333333", "1/3"),
        ("0.75", "3/4"),
        ("0.5", "1/2"),
        ("7", "7"),
        ("-0.5", "-1/2"),
        ("-0.7853981634", "-pi/4"),
    ] {
        assert_eq!(
            identify(value.parse().expect("number")).first().map(String::as_str),
            Some(form),
            "{value}"
        );
    }
}

#[test]
fn nothing_is_made_up() {
    for value in [0.123456789, 0.8391726354, PI + 1e-5, 0., f64::INFINITY, f64::NAN] {
        assert_eq!(identify(value), Vec::<String>::new(), "{value}");
    }
}

proptest! {
    #[test]
    fn every_form_has_the_value(
        constant in prop::sample::select(vec![1., PI, E, SQRT_2, LN_2]),
        p in 1..12,
        q in 1..12,
    ) {
        let x = constant * f64::from(p) / f64::from(q);
        let forms = identify(x);
        prop_assert!((1..=3).contains(&forms.len()));
        for form in forms.iter().filter(|f| !f.contains("gamma")) {
            let value = evaluate(form, None).expect("form");
            prop_assert!((value - x).abs() <= 1e-9 * x.max(1.), "{form} は {value} で、{x} ではない");
        }
    }

    #[test]
    fn any_number_can_be_asked(x: f64) {
        _ = identify(x);
    }
}
