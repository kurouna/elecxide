//! 元: elecxzy `utils/calc/expression.test.ts` の関数、定数、ビット演算。

use std::f64::consts::{E, PI, SQRT_2};

use calc::number;

use super::{error, errors, value, values};
use crate::assert_close;

#[test]
fn commas_inside_a_call_separate_arguments() {
    values(&[
        ("pow(10,100)", 1e100),
        ("max(1,234)", 234.),
        ("sum(1,000)", 1.),
        ("sqrt((1,000,000))", 1000.),
        ("max(1,2)+1,000", 1002.),
        ("(max(1,2)+1,000)*2", 2004.),
        ("max(sqrt(4),1,000)", 2.),
        ("max(1,(2,000))", 2000.),
        ("1,000+max((1,000),2)", 2000.),
    ]);
}

#[test]
fn functions_take_numbers_and_names_ignore_case() {
    values(&[
        ("sqrt(16)", 4.),
        ("SQRT(9)", 3.),
        ("abs(-3)", 3.),
        ("abs(-2.5)", 2.5),
        ("floor(2.7)", 2.),
        ("floor(-2.5)", -3.),
        ("ceil(-2.5)", -2.),
        ("trunc(-2.9)", -2.),
        ("sign(-3)", -1.),
        ("sign(0)", 0.),
        ("max(1,5,3)", 5.),
        ("MAX(1,2)", 2.),
        ("min(1,2)", 1.),
        ("min(1,5,3)", 1.),
        ("min(-5,3)", -5.),
        ("avg(-5,5)", 0.),
        ("avg(1,2,3,4)", 2.5),
        ("sum(1,2,3)", 6.),
        ("hypot(3,4)", 5.),
        ("log(100)", 2.),
        ("log(8,2)", 3.),
        ("ln(1)", 0.),
        ("round(2.5)", 3.),
        // 半分は大きい方へ寄せる
        ("round(-2.5)", -2.),
        ("round(2.3456,2)", 2.35),
        ("round(1234,-2)", 1200.),
        ("round(sin(rad(30)),6)", 0.5),
        ("round(deg(pi),6)", 180.),
    ]);
    assert_eq!(number(value("round(3.14159,2)")), "3.14");
}

#[test]
fn the_number_of_arguments_is_checked() {
    errors(&[
        ("sqrt(1,2)", "sqrt takes 1 argument(s), got 2"),
        ("pow(2)", "pow takes 2 argument(s), got 1"),
        ("max()", "max needs at least one argument"),
        ("round(1,2,3)", "round takes 1-2 arguments, got 3"),
        ("sqrt 4", "Expected ( before 4"),
        ("min", "Expected ("),
        ("round(1,16)", "round needs -15 to 15 digits"),
    ]);
}

#[test]
fn a_value_that_is_not_a_number_does_not_hide_in_a_function() {
    for input in ["max(sqrt(-1), 1)", "min(1, sqrt(-1))", "sum(1, sqrt(-1))"] {
        assert_eq!(error(input), "Result is not a finite number", "{input}");
    }
}

#[test]
fn constants_agree_with_each_other() {
    values(&[
        ("3*man", 30_000.),
        ("2.5*oku", 2.5e8),
        ("1*cho", 1e12),
        ("12*k", 12_000.),
        ("1.2*billion", 1.2e9),
        ("gib", 1_073_741_824.),
        ("round(gb/gib,6)", 0.931_323),
        ("7.5*hour/minute", 450.),
        ("round(50*tsubo,4)", 165.2893),
        ("round(tau/pi,6)", 2.),
        ("round(phi,4)", 1.618),
        ("GB", 1e9),
        ("Man", 10_000.),
        ("oku/man", 10_000.),
        ("thousand", 1000.),
        ("3*million", 3e6),
        ("trillion/billion", 1000.),
        ("gb", 1e9),
        ("mb", 1e6),
        ("kb", 1000.),
        ("tb", 1e12),
        ("kib", 1024.),
        ("mib/kib", 1024.),
        ("tib/gib", 1024.),
        ("tib*tib*tib", 1.329227995784916e36),
        ("hour", 3600.),
        ("minute", 60.),
        ("day/hour", 24.),
        ("week/day", 7.),
        ("round(tsubo,6)", 3.305_785),
    ]);
    for (input, expected) in [
        ("pi", PI),
        ("PI", PI),
        ("e", E),
        ("2^0.5", SQRT_2),
        ("8*percent", 0.08),
        ("1200*3.5*percent", 42.),
        ("5*permille", 0.005),
        ("25*bp", 0.0025),
        ("BP", 0.0001),
        ("100*bp/percent", 1.),
        ("121*tsubo", 400.),
    ] {
        assert_close(value(input), expected, 1e-12 * expected.max(1.));
    }
    for (a, b) in [
        ("man*man", "oku"),
        ("oku*man", "cho"),
        ("cho", "trillion"),
        ("k", "thousand"),
        ("k*k", "million"),
        ("million*k", "billion"),
        ("kib^2", "mib"),
        ("kib*kib", "mib"),
        ("kb", "k"),
        ("kib^3", "gib"),
        ("kib^4", "tib"),
        ("kb*kb", "mb"),
        ("mb*kb", "gb"),
        ("gb*kb", "tb"),
        ("60*minute", "hour"),
        ("24*hour", "day"),
        ("7*day", "week"),
        ("round(121*tsubo,9)", "400"),
        ("round(10000*bp,9)", "round(100*percent,9)"),
        ("round(1000*permille,9)", "1"),
        ("round(ln(e),12)", "1"),
    ] {
        assert_eq!(value(a), value(b), "{a} と {b}");
    }
}

#[test]
fn integers_work_bit_by_bit() {
    values(&[
        ("1|2", 3.),
        ("6&3", 2.),
        ("1|2&3", 3.),
        ("1<<4", 16.),
        ("256>>4", 16.),
        ("1<<2+1", 8.),
        ("~0", -1.),
        ("xor(12,10)", 6.),
        ("and(12,10)", 8.),
        ("or(12,10)", 14.),
        ("shl(1,8)", 256.),
        ("shr(256,8)", 1.),
        ("not(0)", -1.),
        ("-1>>1", -1.),
        ("-8>>2", -2.),
        ("-1 & 255", 255.),
        ("~2147483647", -2_147_483_648.),
        ("-2147483648 & 1", 0.),
        ("2147483647 & 1", 1.),
        ("gib|0", 1_073_741_824.),
        ("mib<<1", 2_097_152.),
        // 動かす量は下の 5 ビットだけを見る
        ("1<<33", 2.),
    ]);
    for (input, symbol) in [
        ("2^40 & 1", "&"),
        ("1.5 | 1", "|"),
        ("2.5 & 1", "&"),
        ("2147483648 & 1", "&"),
        ("-2147483649 & 1", "&"),
        ("gib*2|0", "|"),
        ("tb&1", "&"),
        ("~1.5", "~"),
    ] {
        assert_eq!(error(input), format!("{symbol} needs 32-bit integers"), "{input}");
    }
}

#[test]
fn factorials_need_a_small_whole_number() {
    values(&[("5!", 120.), ("0!", 1.), ("fact(5)", 120.), ("3!+1", 7.)]);
    let needs_whole = "Factorial needs a non-negative integer";
    errors(&[
        ("(-1)!", needs_whole),
        ("(-3)!", needs_whole),
        ("2.5!", needs_whole),
        ("percent!", needs_whole),
        ("200!", "Factorial is too large"),
        ("k!", "Factorial is too large"),
    ]);
}

#[test]
fn divisors_and_multiples_need_whole_numbers() {
    values(&[
        ("gcd(12,18)", 6.),
        ("lcm(4,6)", 12.),
        ("gcd(-6)", 6.),
        ("lcm(-6)", 6.),
        ("lcm(-4,6)", 12.),
        ("gcd(-12,18)", 6.),
        ("lcm(0, 5)", 0.),
        // 先に割るので、積が 2^53 を超えても正確
        ("lcm(94906267*7, 94906267*11)", 94_906_267. * 77.),
    ]);
    errors(&[
        ("gcd(2.5,5)", "gcd needs whole numbers"),
        ("gcd(2.5)", "gcd needs whole numbers"),
        ("lcm(2.5,3)", "lcm needs whole numbers"),
    ]);
}

/// 途中の積が倍精度を超えると、無限大の余りを取り続けて終わらなくなる。
#[test]
fn a_huge_least_common_multiple_is_refused() {
    let primes = "9007199254740881,9007199254740847,9007199254740761,9007199254740727,9007199254740677";
    let many = (0..21).map(|i| (9_007_199_254_740_881_u64 - 2 * i).to_string()).collect::<Vec<_>>().join(",");
    for args in [primes, &many] {
        let expected = Err("the least common multiple is too large to be exact".into());
        assert_eq!(calc::evaluate(&format!("lcm({args})"), None), expected);
    }
    assert_eq!(calc::evaluate(&format!("gcd({primes})"), None), Ok(1.));
    assert_eq!(calc::evaluate("lcm(9007199254740991, 9007199254740991)", None), Ok(9_007_199_254_740_991.));
}

/// elecxzy は誤りにする。
#[test]
fn a_factorial_can_be_raised() {
    for (input, value) in
        [("3!^2", 36.), ("3!!^2", 518_400.), ("2^3!", 64.), ("-3!^2", -36.), ("2^3!^2", 2f64.powi(36))]
    {
        assert_eq!(calc::evaluate(input, None), Ok(value), "{input}");
    }
}
