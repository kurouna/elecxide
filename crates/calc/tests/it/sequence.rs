//! 元: elecxzy `utils/calc/mathkit.test.ts` の数列。

use calc::{Pattern, sequence};
use proptest::prelude::*;

use crate::assert_close;

#[track_caller]
fn check(values: &[f64], pattern: Pattern, next: f64) {
    let found = sequence(values).unwrap_or_else(|e| panic!("{values:?}: {e}"));
    assert_eq!((found.pattern, found.next), (pattern, next), "{values:?}");
}

#[test]
fn simple_rules_are_recognized() {
    check(&[7., 7., 7.], Pattern::Constant, 7.);
    check(&[2., 5., 8., 11.], Pattern::Arithmetic { difference: 3. }, 14.);
    check(&[10., 8., 6.], Pattern::Arithmetic { difference: -2. }, 4.);
    check(&[2., 6., 18., 54.], Pattern::Geometric { ratio: 3. }, 162.);
    check(&[64., 32., 16.], Pattern::Geometric { ratio: 0.5 }, 8.);
    check(&[1., 4., 9., 16.], Pattern::Polynomial { degree: 2 }, 25.);
    check(&[1., 3., 6., 10., 15.], Pattern::Polynomial { degree: 2 }, 21.);
    check(&[1., 8., 27., 64., 125., 216.], Pattern::Polynomial { degree: 3 }, 343.);
}

#[test]
fn no_rule_is_made_up() {
    let unknown = Err("the numbers do not follow a simple pattern".into());
    for values in [&[1., 1., 2., 3., 5., 8.][..], &[3., 1., 4., 1., 5., 9.], &[1., 4., 9.]] {
        assert_eq!(sequence(values), unknown, "{values:?}");
    }
    for values in [&[][..], &[1.], &[1., 2.]] {
        let few = "at least three numbers are needed to guess a sequence";
        assert_eq!(sequence(values), Err(few.into()));
    }
}

proptest! {
    #[test]
    fn polynomials_predict_their_next_term(a in 1..20, b in -20..20, c in -20..20, step in 1..50) {
        let at = |n: i32| f64::from(a * n * n + b * n + c);
        check(&[0, 1, 2, 3, 4, 5].map(at), Pattern::Polynomial { degree: 2 }, at(6));
        let line: Vec<_> = (0..8).map(|n| f64::from(c + step * n)).collect();
        let found = sequence(&line).expect("pattern");
        prop_assert_eq!(found.pattern, Pattern::Arithmetic { difference: f64::from(step) });
        assert_close(found.next, f64::from(c + step * 8), 1e-9);
    }
}

#[test]
fn values_near_the_limit_are_refused() {
    for values in
        [&[1e308, -1e308, 1e308][..], &[-1e308, 1e308, 1.], &[1e-308, 1e308, 1e-308], &[1e306, 1e307, 1e308]]
    {
        assert_eq!(sequence(values), Err("the numbers are too large".into()), "{values:?}");
    }
}
