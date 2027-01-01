//! 元: elecxzy `utils/calc/rational.test.ts`。

use std::time::Duration;

use calc::{Natural, Rational, rationals};
use proptest::prelude::*;
use stopwatch::{time, within};

fn read(text: &str) -> Vec<String> {
    rationals(text).expect(text).iter().map(ToString::to_string).collect()
}

fn sum(text: &str) -> Rational {
    Rational::sum(&rationals(text).expect(text)).expect(text)
}

fn ratio(is_negative: bool, n: Natural, d: Natural) -> f64 {
    Rational::new(is_negative, n, d).expect("denominator").to_f64()
}

#[test]
fn fractions_and_decimals_are_read_exactly() {
    for (text, expected) in [
        ("42 -7", &["42", "-7"][..]),
        ("1/2 -3/6 4/2", &["1/2", "-1/2", "2"]),
        ("0.1 0.25 -1.5 .5 1.000", &["1/10", "1/4", "-3/2", "1/2", "1"]),
        ("1,234 １／２", &["1234", "1/2"]),
        ("0/5 -0", &["0", "0"]),
        ("123456789012345678901234567890", &["123456789012345678901234567890"]),
        ("1/2 1/3", &["1/2", "1/3"]),
        ("1 0.5 3/4", &["1", "1/2", "3/4"]),
        ("10/2", &["5"]),
        ("a 1/2\nb 1/3（c 1/6）", &["1/2", "1/3", "1/6"]),
        ("5万 3百万 .5万 1/2万 3万/4", &["50000", "3000000", "5000", "1/20000", "7500"]),
        ("0x2c -0b101 0o17", &["44", "-5", "15"]),
        ("1e3 25e-1 -1E+2 1.5e1万", &["1000", "5/2", "-100", "150000"]),
        // 文の終わりの点は、数の続きではない
        ("合計は 5.", &["5"]),
        ("1.5. 次は 0x10. 終わり", &["3/2", "16"]),
        // 閉じ括弧の後ろは、引き算
        ("10-3 (5)-3", &["10", "3", "5", "3"]),
        ("1,2345 12,345,6789", &["1", "2345", "12345", "6789"]),
    ] {
        assert_eq!(read(text), expected, "{text}");
    }
}

#[test]
fn what_is_not_one_number_is_passed_over() {
    for text in [
        "",
        "hello",
        "1/0",
        "1..6",
        "1...",
        "2026/09/06",
        "1/2/3",
        "1.2.3",
        "v2",
        "1.5/2",
        "1e3/2",
        "1/0万",
        "641x1",
        "138a",
        "236,641x1",
        "0b12",
        "0xFF/2",
    ] {
        assert_eq!(read(text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_number_with_too_many_digits_is_refused() {
    let long = "3".repeat(1001);
    for text in [&long, &format!("0x{long}"), &format!("0.{long}"), &format!("1/{long}")] {
        assert_eq!(rationals(text), Err("a number is too long to add exactly".into()));
    }
    assert!(rationals(&long[1..]).is_ok());
}

#[test]
fn an_exponent_that_is_too_large_is_refused_before_it_is_written_out() {
    for text in ["1e1000", "1e-1001", "1e999999999", "1e-999999999", "2e99999999999999999999", "1e999万"] {
        assert_eq!(rationals(text), Err("a number is too long to add exactly".into()), "{text}");
    }
    assert_eq!(sum("1e+300 -1e300 1e-999 -1e-999").to_string(), "0");
}

#[test]
fn japanese_amounts_have_the_same_sum_as_in_the_plain_sum() {
    // elecxzy は位を落として 208 とする
    let text = "売上 3百万円、経費 5千円、雑費 200円";
    assert_eq!(sum(text).to_string(), "3005200");
    assert_eq!(calc::numbers(text).iter().map(|n| n.value).sum::<f64>(), 3_005_200.);
}

#[test]
fn sums_are_never_rounded() {
    assert_eq!(sum("1/2 1/3 1/6").to_string(), "1");
    assert_eq!(sum("a 1/2\nb 1/3\nc 1/6").to_string(), "1");
    assert_eq!(sum("1/3 1/3 1/3").to_string(), "1");
    assert_eq!(sum("0.1 0.2").to_string(), "3/10");
    assert_eq!(sum("").to_string(), "0");
    let harmonic: Vec<_> = (1..=10).map(|n| format!("1/{n}")).collect();
    assert_eq!(sum(&harmonic.join(" ")).to_string(), "7381/2520");
}

#[test]
fn a_zero_denominator_is_impossible() {
    assert_eq!(Rational::new(false, Natural::from(1), Natural::default()), None);
}

#[test]
fn parts_beyond_a_double_still_have_a_ratio() {
    let ten = Natural::power_of_ten;
    let one = || Natural::from(1);
    let times = |n: u64, by: &Natural| Natural::from(n).times(by);
    assert!(ratio(false, ten(40), Natural::from(3)) > 1e39);
    assert_eq!(ratio(false, times(3, &ten(400)).plus(&one()), times(2, &ten(400))), 1.5);
    assert_eq!(ratio(false, one(), ten(400)), 0.);
    assert_eq!(ratio(false, one(), ten(400).plus(&Natural::from(7))), 0.);
    let (n, d) = (times(7, &ten(400)).plus(&one()), times(4, &ten(400)).plus(&Natural::from(3)));
    assert_eq!(ratio(true, n, d), -1.75);
    // 1 度の `powi` では、2^1025 が溢れて 0 になる OS がある
    let small = |power: i32| 2f64.powi(-1000) * 2f64.powi(power + 1000);
    assert_eq!(ratio(true, one(), one().raised(1025)), -small(-1025));
    assert_eq!(ratio(true, Natural::from(3), one().raised(1030)), -3. * small(-1030));
    assert_eq!(ratio(false, times(5, &ten(307)), times(18, &ten(307)).plus(&one())), 5. / 18.);
}

#[test]
fn a_large_selection_ends_soon() {
    let text = "coffee 1/3 and 250 yen plus some prose here\n".repeat(10_000);
    let found = rationals(&text).expect("rational");
    assert_eq!(found.len(), 20_000);
    assert_eq!(Rational::sum(&found).expect("sum").to_string(), "7510000/3");
}

#[test]
fn long_numbers_that_share_no_denominator_end_soon() {
    let text: String = (1..1000).map(|i| format!("1e-{i} ")).collect();
    // 最適化しないビルドでも。桁の上限が 1 万だと、最適化しても 4 秒かかる
    let found = within(Duration::from_secs(5), || sum(&text).to_string());
    assert_eq!(found, format!("{}/1{}", "1".repeat(999), "0".repeat(999)));
}

proptest! {
    #[test]
    fn the_order_does_not_change_the_sum(
        pairs in prop::collection::vec((-1000i64..1000, 1u64..1000), 1..20),
    ) {
        let one = |(n, d): &(i64, u64)| {
            Rational::new(*n < 0, Natural::from(n.unsigned_abs()), Natural::from(*d)).expect("rational")
        };
        let forward: Vec<_> = pairs.iter().map(one).collect();
        let backward: Vec<_> = pairs.iter().rev().map(one).collect();
        prop_assert_eq!(Rational::sum(&forward), Rational::sum(&backward));
        let negated: Vec<_> = pairs.iter().map(|(n, d)| one(&(-n, *d))).chain(forward.clone()).collect();
        prop_assert_eq!(Rational::sum(&negated).expect("sum").to_string(), "0");
        let near: f64 = pairs.iter().map(|(n, d)| *n as f64 / *d as f64).sum();
        prop_assert!((Rational::sum(&forward).expect("sum").to_f64() - near).abs() < 1e-9);
    }

    #[test]
    fn a_ratio_does_not_depend_on_a_common_scale(a in 1u64.., b in 1u64.., digits in 0usize..700) {
        let scale = Natural::power_of_ten(digits);
        let part = |n: u64| Natural::from(n).times(&scale);
        let expected = a as f64 / b as f64;
        let near = ratio(false, part(a).plus(&Natural::from(1)), part(b));
        if digits > 20 {
            prop_assert!((near - expected).abs() <= expected * 1e-12);
        }
        // 符号だけを替えたら、値も符号だけが替わる
        let (small, negative) = (ratio(false, Natural::from(a), part(b)), ratio(true, Natural::from(a), part(b)));
        prop_assert_eq!(negative, -small);
    }

    #[test]
    fn any_text_can_be_read(text in prop_oneof![".{0,120}", "[0-9０９/,.+ a-]{0,60}"]) {
        for value in rationals(&text).expect("rational") {
            prop_assert!(value.to_f64().is_finite());
        }
    }
}

#[test]
fn a_sum_whose_denominator_keeps_growing_is_refused() {
    let too_long = || Err("the exact sum is too long".into());
    let all =
        |text: &str| within(Duration::from_secs(5), || Rational::sum(&rationals(text).expect("rational")));
    // どれも共通の約数が無いので、分母は掛け合わせた長さになる
    let harmonic: String = (1..=20_000).map(|i| format!("1/{i} ")).collect();
    assert_eq!(all(&harmonic), too_long());
    let long: String = (0..200).map(|i| format!("1/1{}{} ", "0".repeat(900), 2 * i + 1)).collect();
    assert_eq!(all(&long), too_long());
    assert!(all(&(1..=500).map(|i| format!("1/{i} ")).collect::<String>()).is_ok());
}

#[test]
fn the_largest_values_stay_finite() {
    for text in ["1e308", "1.7976931348623157e308", "-1e308", "9e307"] {
        assert_eq!(sum(text).to_f64(), text.parse::<f64>().expect("number"), "{text}");
    }
    assert_eq!(sum("1e308 1e308").to_f64(), f64::INFINITY);
    assert_eq!(sum("1e308 1/3").to_f64(), 1e308);
}

/// 断られないぎりぎりの長さが続いても、分母の種類が同じなら待たせない。
#[test]
fn repeated_denominators_are_added_quickly() {
    let once: String = (1..=2000).map(|i| format!("1/{i} ")).collect();
    let once = rationals(&once).expect("rational");
    let (single, took) = time(|| Rational::sum(&once).expect("sum"));
    let limit = took * 8 + Duration::from_millis(200);
    let many = within(limit, || Rational::sum(&vec![once; 40].concat()).expect("sum"));
    assert_eq!(many, Rational::sum(&vec![single; 40]).expect("sum"));
}

#[test]
fn groups_of_digits_that_go_on_and_on_are_read_once() {
    for tail in ["x", "/5/6", ".1.2"] {
        let text = |n: usize| format!("1{}{tail}", ",234".repeat(n));
        assert_eq!(read(&text(3)), [""; 0], "{tail}");
        let long = text(50_000);
        within(Duration::from_secs(2), || assert!(rationals(&long).expect("read").is_empty()));
    }
}

fn written() -> impl Strategy<Value = String> {
    let magnitude = prop::sample::select(vec!["", "", "十", "百", "千", "万", "億", "百万"]);
    let decimal = (0u32..9_999_999, any::<bool>(), prop::option::of(0u32..999), magnitude);
    let decimal = decimal.prop_map(|(n, is_grouped, fraction, magnitude)| {
        let whole = if is_grouped { calc::grouped(f64::from(n)) } else { n.to_string() };
        format!("{whole}{}{magnitude}", fraction.map_or(String::new(), |f| format!(".{f}")))
    });
    prop_oneof![
        3 => decimal,
        1 => (0u32..9999, -9i32..9).prop_map(|(n, e)| format!("{n}e{e}")),
        1 => any::<u16>().prop_map(|n| format!("0x{n:x}")),
        1 => any::<u16>().prop_map(|n| format!("0b{n:b}")),
    ]
}

proptest! {
    /// 分数の無い文章では、`calc-sum-region` と同じ数を読む。
    #[test]
    fn exact_reading_finds_the_same_numbers(
        tokens in prop::collection::vec(
            (
                prop::sample::select(vec!["", "-", "約", "(", "(1)-", "2026-"]),
                written(),
                prop::sample::select(vec![" ", "、", "円、", ". ", ") ", ")-", "。", "\n"]),
            ),
            1..8,
        ),
    ) {
        let text: String = tokens.iter().map(|(a, b, c)| format!("{a}{b}{c}")).collect();
        let exact: Vec<_> = rationals(&text).expect("read").iter().map(Rational::to_f64).collect();
        let plain: Vec<_> = calc::numbers(&text).iter().map(|n| n.value).collect();
        prop_assert_eq!(exact.len(), plain.len(), "{}", text);
        for (a, b) in exact.iter().zip(&plain) {
            prop_assert!((a - b).abs() <= b.abs() * 1e-14, "{}: {} {}", text, a, b);
        }
    }
}
