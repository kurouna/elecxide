//! 元: elecxzy `utils/calc/mathkit.test.ts` と `numbertheory.test.ts`。

use calc::{Factors, Natural, Perfection, bezout, binomial, factorize, gcd, inverse, lcm};
use proptest::prelude::*;

const NOT_WHOLE: &str = "every number must be a whole number";
const BOTH_WHOLE: &str = "both numbers must be whole numbers";

fn factors(n: impl Into<f64>) -> Factors {
    factorize(n.into()).expect("factors")
}

#[test]
fn common_divisors_and_multiples() {
    assert_eq!(gcd(&[12., 18.]), Ok(6.));
    assert_eq!(gcd(&[12., 18., 30.]), Ok(6.));
    assert_eq!(gcd(&[7., 13.]), Ok(1.));
    assert_eq!(gcd(&[-12., 18.]), Ok(6.));
    assert_eq!(gcd(&[0., 5.]), Ok(5.));
    assert_eq!(lcm(&[4., 6.]), Ok(12.));
    assert_eq!(lcm(&[2., 3., 4.]), Ok(12.));
    assert_eq!(lcm(&[5., 0.]), Ok(0.));
    assert_eq!((gcd(&[12.]), lcm(&[12.])), (Ok(12.), Ok(12.)));
    assert_eq!((gcd(&[1.5]), lcm(&[1.5])), (Err(NOT_WHOLE.into()), Err(NOT_WHOLE.into())));
    assert_eq!(gcd(&[]), Err("no numbers to work with".into()));
    let too_large = "the least common multiple is too large to be exact";
    assert_eq!(lcm(&[99_999_989., 99_999_971., 99_999_959.]), Err(too_large.into()));
}

#[test]
fn whole_numbers_split_into_primes() {
    for (n, written) in
        [(360., "2^3 * 3^2 * 5"), (97., "97"), (1024., "2^10"), (-12., "-1 * 2^2 * 3"), (1., "1"), (0., "0")]
    {
        assert_eq!(factors(n).to_string(), written);
    }
    assert_eq!(factorize(1.5), Err("only whole numbers can be factorized".into()));
    let too_large = Err("the number is too large to factorize here".into());
    assert_eq!(factorize(2f64.powi(42) + 1.), too_large);
    // 2^42 より小さい、いちばん大きい素数
    assert!(factors(4_398_046_511_093.).is_prime());
}

#[test]
fn arithmetic_functions_match_the_textbook() {
    for (n, count, sum, totient, moebius) in
        [(1, 1, 1, 1, 1), (12, 6, 28, 4, 0), (30, 8, 72, 8, -1), (97, 2, 98, 96, -1), (360, 24, 1170, 96, 0)]
    {
        let f = factors(n);
        let found = (f.divisor_count(), f.divisor_sum(), f.totient(), f.moebius());
        assert_eq!(found, (count, sum, totient, moebius), "{n}");
    }
    let kinds = [6, 28, 496, 12, 8, 97, 1].map(|n| factors(n).perfection());
    use Perfection::{Abundant, Deficient, Perfect};
    assert_eq!(kinds, [Perfect, Perfect, Perfect, Abundant, Deficient, Deficient, Deficient]);
}

#[test]
fn a_modular_inverse_needs_coprime_numbers() {
    assert_eq!(inverse(3., 7.), Ok(5));
    assert_eq!(inverse(17., 3120.), Ok(2753));
    assert_eq!(inverse(4., 8.), Err("4 and 8 are not coprime, so there is no inverse".into()));
    for modulus in [1., 0., -7.] {
        let refused = "the modulus must be a whole number of 2 or more";
        assert_eq!(inverse(3., modulus), Err(refused.into()));
    }
    assert_eq!(inverse(1.5, 7.), Err(BOTH_WHOLE.into()));
    assert_eq!(inverse(3., 7.5), Err(BOTH_WHOLE.into()));
    assert_eq!(bezout(240., 46.).map(|b| b.gcd), Ok(2));
    assert_eq!(bezout(17., 5.).map(|b| b.gcd), Ok(1));
    assert_eq!(bezout(5., 0.).map(|b| b.gcd), Ok(5));
    assert_eq!(bezout(0., 0.).map(|b| b.gcd), Ok(0));
}

#[test]
fn binomials_are_exact() {
    let written = |n, k| binomial(n, k).map(|n| n.to_string());
    assert_eq!(written(5., 2.), Ok("10".into()));
    assert_eq!(written(10., 0.), Ok("1".into()));
    assert_eq!(written(100., 50.), Ok("100891344545564193334812497256".into()));
    assert_eq!(written(200., 100.).map(|s| s.len()), Ok(59));
    assert_eq!(written(9_007_199_254_740_991., 1.), Ok("9007199254740991".into()));
    assert_eq!(written(5., 6.), Err("the lower number must not exceed the upper one".into()));
    assert_eq!(written(-1., 0.), Err("neither number may be negative".into()));
    assert_eq!(written(1.5, 1.), Err(BOTH_WHOLE.into()));
}

#[test]
fn a_binomial_takes_a_bounded_number_of_steps() {
    let refused = Err("the lower number must be within 20000 of 0 or of the upper one".into());
    assert_eq!(binomial(10_000_000., 5_000_000.), refused);
    assert_eq!(binomial(9_007_199_254_740_991., 4_503_599_627_370_495.), refused);
    assert_eq!(binomial(10_000_000., 1.), Ok(Natural::from(10_000_000)));
    assert_eq!(binomial(40_002., 20_001.), refused);
    assert!(binomial(40_000., 20_000.).is_ok());
    assert_eq!(binomial(10_000_000., 9_999_999.), Ok(Natural::from(10_000_000)));
}

proptest! {
    #[test]
    fn factors_multiply_back(n in 2u32..5_000_000) {
        let f = factors(n);
        prop_assert_eq!(f.primes.iter().map(|(p, e)| p.pow(*e)).product::<u64>(), u64::from(n));
        prop_assert!(f.primes.iter().all(|(p, _)| factors(*p as f64).is_prime()));
    }

    #[test]
    fn arithmetic_functions_agree_with_counting(n in 1u64..3000) {
        let f = factors(n as f64);
        let divisors: Vec<_> = (1..=n).filter(|d| n.is_multiple_of(*d)).collect();
        prop_assert_eq!(f.divisor_count(), divisors.len() as u64);
        prop_assert_eq!(f.divisor_sum(), divisors.iter().sum::<u64>());
        prop_assert_eq!(f.is_prime(), divisors.len() == 2);
        let coprime = (1..=n).filter(|k| gcd(&[*k as f64, n as f64]) == Ok(1.)).count();
        prop_assert_eq!(f.totient(), coprime as u64);
    }

    #[test]
    fn divisors_and_multiples_divide(a in 1i64..100_000, b in 1i64..100_000) {
        let (x, y) = (a as f64, b as f64);
        let (g, l) = (gcd(&[x, y]).expect("whole numbers") as i64, lcm(&[x, y]).expect("whole numbers") as i64);
        prop_assert_eq!((a % g, b % g, l % a, l % b, g * l), (0, 0, 0, 0, a * b));
    }

    #[test]
    fn bezout_solves_its_equation(a in -(1i64 << 53) + 1..1 << 53, b in -(1i64 << 53) + 1..1 << 53) {
        let s = bezout(a as f64, b as f64).expect("whole numbers");
        let sum = i128::from(a) * i128::from(s.x) + i128::from(b) * i128::from(s.y);
        prop_assert_eq!(sum, s.gcd.into());
        prop_assert!(s.gcd >= 0);
    }

    #[test]
    fn an_inverse_multiplies_to_one(a in 1i64..10_000, m in 2i64..10_000) {
        if let Ok(inverse) = inverse(a as f64, m as f64) {
            prop_assert!((0..m).contains(&inverse));
            prop_assert_eq!(a * inverse % m, 1);
        }
    }

    #[test]
    fn binomials_follow_pascals_triangle(n in 1u32..200, k in 0u32..200) {
        prop_assume!(k <= n);
        let choose = |n: u32, k: u32| binomial(n.into(), k.into()).expect("whole numbers");
        prop_assert_eq!(choose(n, k), choose(n, n - k));
        if k >= 1 && k < n {
            prop_assert_eq!(choose(n, k), choose(n - 1, k - 1).plus(&choose(n - 1, k)));
        }
    }
}
