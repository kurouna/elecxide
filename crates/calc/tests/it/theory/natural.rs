//! 桁に限りの無い自然数を、`u128` と突き合わせる。

use calc::Natural;
use proptest::prelude::*;

fn natural(n: u128) -> Natural {
    Natural::parse(&n.to_string()).expect("digits")
}

fn long() -> impl Strategy<Value = Natural> {
    "[0-9]{1,300}".prop_map(|digits| Natural::parse(&digits).expect("digits"))
}

/// 32 ビットの桁が、端の値になりやすい数。
fn edgy() -> impl Strategy<Value = Natural> {
    let limb = prop::sample::select(vec![0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_fffe, 0xffff_ffffu64]);
    prop::collection::vec(limb, 1..8).prop_map(|limbs| {
        limbs.into_iter().fold(Natural::default(), |n, limb| n.raised(32).plus(&Natural::from(limb)))
    })
}

#[test]
fn only_digits_are_read() {
    for text in ["", "-1", "1.5", "１", "a"] {
        assert_eq!(Natural::parse(text), None, "{text}");
    }
    assert_eq!(Natural::parse("000"), Some(Natural::default()));
    assert_eq!(Natural::power_of_ten(20).to_string(), format!("1{}", "0".repeat(20)));
}

#[test]
fn nothing_is_divided_by_zero() {
    assert_eq!(Natural::from(1).divided(&Natural::default()), None);
    assert_eq!(Natural::from(1).ratio(&Natural::default()), None);
}

proptest! {
    #[test]
    fn arithmetic_matches_u128(a in 0u128..1 << 120, b in 0u128..1 << 120, small: u64, by in 0usize..8) {
        let (x, y) = (natural(a), natural(b));
        prop_assert_eq!(x.to_string(), a.to_string());
        prop_assert_eq!(x.plus(&y), natural(a + b));
        prop_assert_eq!(x.difference(&y), natural(a.abs_diff(b)));
        prop_assert_eq!(x.cmp(&y), a.cmp(&b));
        prop_assert_eq!(x.raised(by), natural(a << by));
        prop_assert_eq!(x.bits(), (u128::BITS - a.leading_zeros()) as usize);
        prop_assert_eq!(x.to_f64(), a as f64);
        let (small, half) = (u128::from(small), a >> 64);
        prop_assert_eq!(natural(half).times(&natural(small)), natural(half * small));
        let divided = a.checked_div(b).map(|q| (natural(q), natural(a % b)));
        prop_assert_eq!(x.divided(&y), divided);
    }

    #[test]
    fn division_undoes_multiplication(a in prop_oneof![long(), edgy()], b in prop_oneof![long(), edgy()]) {
        prop_assume!(!b.is_zero());
        let (quotient, rest) = a.divided(&b).expect("divisor");
        prop_assert!(rest < b);
        prop_assert_eq!(quotient.times(&b).plus(&rest), a);
    }

    #[test]
    fn digits_read_back(digits in "[1-9][0-9]{0,200}") {
        prop_assert_eq!(Natural::parse(&digits).expect("digits").to_string(), digits.clone());
        prop_assert_eq!(Natural::parse(&digits).expect("digits").to_f64(), digits.parse::<f64>().expect("digits"));
    }

    #[test]
    fn a_ratio_is_the_nearest_double(a in 1u64..1 << 53, b in 1u64..1 << 53) {
        // どちらも正確に表せるので、割り算 1 回が最も近い値になる
        let ratio = Natural::from(a).ratio(&Natural::from(b));
        prop_assert_eq!(ratio, Some(a as f64 / b as f64));
    }

    #[test]
    fn the_common_divisor_divides_both(a in long(), b in long(), c in 1u64..1 << 40) {
        let c = Natural::from(c);
        let (x, y) = (a.times(&c), b.times(&c));
        prop_assume!(!x.is_zero() || !y.is_zero());
        let gcd = x.gcd(&y);
        for (n, by) in [(&x, &gcd), (&y, &gcd), (&gcd, &c)] {
            prop_assert!(n.divided(by).expect("divisor").1.is_zero());
        }
    }
}
