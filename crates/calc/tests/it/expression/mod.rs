//! 元: elecxzy `utils/calc/expression.test.ts`、`normalize.test.ts`。

mod extract;
mod names;
mod property;

use calc::{describe, evaluate, number};

#[track_caller]
fn value(input: &str) -> f64 {
    evaluate(input, None).unwrap_or_else(|e| panic!("{input}: {e}"))
}

#[track_caller]
fn error(input: &str) -> String {
    evaluate(input, None).expect_err(input)
}

#[track_caller]
fn values(cases: &[(&str, f64)]) {
    for (input, expected) in cases {
        assert_eq!(value(input), *expected, "{input}");
    }
}

#[track_caller]
fn errors(cases: &[(&str, &str)]) {
    for (input, expected) in cases {
        assert_eq!(error(input), *expected, "{input}");
    }
}

#[test]
fn operators_follow_their_precedence() {
    values(&[
        ("1+2", 3.),
        ("10 - 4", 6.),
        ("6*7", 42.),
        ("7/2", 3.5),
        ("7%3", 1.),
        ("1+2*3", 7.),
        ("(1+2)*3", 9.),
        ("2*3+4*5", 26.),
        ("2^3^2", 512.),
        ("2*3^2", 18.),
        ("2^-2", 0.25),
        ("-2^2", -4.),
        ("(-2)^2", 4.),
        ("--3", 3.),
        ("-  -3", 3.),
        ("10-3-2", 5.),
        ("100/5/2", 10.),
        ("-5+3", -2.),
        ("-5*-3", 15.),
        ("-7/2", -3.5),
        ("-7%3", -1.),
        ("3-10", -7.),
        ("5.5%2", 1.5),
        ("6.25^0.5", 2.5),
    ]);
}

#[test]
fn numbers_can_be_written_in_several_ways() {
    values(&[
        (".5+.5", 1.),
        ("1.", 1.),
        ("0.", 0.),
        (".25", 0.25),
        (".5*.5", 0.25),
        ("1.23456789012", 1.23456789012),
        ("2e3", 2000.),
        ("1.5e-2", 0.015),
        ("0xff", 255.),
        ("0XFF+1", 256.),
        ("0b1010", 10.),
        ("0o17", 15.),
        ("-0xff", -255.),
        ("-0b1010", -10.),
    ]);
    assert!(value("1e-320") > 0.);
}

#[test]
fn an_unfinished_exponent_is_not_swallowed() {
    errors(&[("2e", "Unexpected token: e"), ("3e+", "Unexpected token: e")]);
}

#[test]
fn commas_group_digits_by_three() {
    values(&[
        ("1,000 + 2,310", 3310.),
        ("1,234,567*2", 2_469_134.),
        ("1,234.5+0.5", 1235.),
        ("-1,000", -1000.),
        ("(1,000+2,000)*3", 9000.),
        ("1,000万", 1e7),
        ("１，０００＋２，３１０", 3310.),
        ("1,000.", 1000.),
        ("1,000e3", 1e6),
        ("1,234.5e-1", 123.45),
        ("1,500万+5千", 15_005_000.),
    ]);
    for input in ["1,2345", "1,23", "1234,567", "1,000,0", "1, 000", ".5,000", "0x1,000"] {
        assert_eq!(error(input), "Unexpected token: ,", "{input}");
    }
}

#[test]
fn unbalanced_parentheses_are_reported() {
    errors(&[
        ("(1+2", "Expected )"),
        ("1+2)", "Unexpected token: )"),
        ("1,000)", "Unexpected token: )"),
        (")1,000", "Unexpected token: )"),
        ("max(1,000", "Expected )"),
        ("(1 2)", "Expected ) before 2"),
    ]);
}

#[test]
fn unknown_names_and_characters_are_named_in_the_error() {
    errors(&[
        ("foo+1", "Unknown name: foo"),
        ("1 + apple", "Unknown name: apple"),
        ("1 $ 2", "Unexpected character: $"),
        ("1+😀", "Unexpected character: 😀"),
        ("😀+1", "Unexpected character: 😀"),
        ("1 + 円", "Unexpected character: 円"),
        ("1<2", "Unexpected character: <"),
        ("pi(3)", "Unexpected token: ("),
        ("3pi", "Unexpected token: pi"),
        ("man(2)", "Unexpected token: ("),
        ("3man", "Unexpected token: man"),
        ("total", "Unknown name: total"),
        ("toString", "Unknown name: tostring"),
        ("hasOwnProperty", "Unknown name: hasownproperty"),
        ("__proto__", "Unknown name: __proto__"),
        ("__proto__(1)", "Unknown name: __proto__"),
        ("constructor", "Unknown name: constructor"),
        ("constructor(1)", "Unknown name: constructor"),
        ("あ", "Unexpected character: あ"),
        ("1 @ 2", "Unexpected character: @"),
        ("1 # 2", "Unexpected character: #"),
        ("\"1\"", "Unexpected character: \""),
        ("12abc", "Unexpected token: abc"),
        ("12😀34", "Unexpected character: 😀"),
        ("😀😀😀", "Unexpected character: 😀"),
        ("0xFFg", "Unexpected token: g"),
        ("1+", "Unexpected end of expression"),
        ("*", "Unexpected token: *"),
        ("1\u{0}2", "Unexpected character: \0"),
    ]);
}

#[test]
fn kanji_magnitudes_follow_a_number() {
    values(&[
        ("3百万", 3e6),
        ("5千", 5000.),
        ("1万", 10_000.),
        ("3万", 30_000.),
        ("2億", 2e8),
        ("3兆", 3e12),
        ("1.5億", 1.5e8),
        ("3百万+5千", 3_005_000.),
        ("3百万*0", 0.),
        ("1.5億*2", 3e8),
        ("3百万/man", 300.),
        ("(1万+2千)*3", 36_000.),
        ("0.5万", 5000.),
        (".5万", 5000.),
        ("-3百万", -3e6),
        ("1e3万", 1e7),
    ]);
    errors(&[
        ("千", "Unexpected character: 千"),
        ("百万", "Unexpected character: 百"),
        ("3百万百", "Unexpected character: 百"),
        ("0xFF万", "Unexpected character: 万"),
        ("3 百万", "Unexpected character: 百"),
        ("3千万億", "Unexpected character: 億"),
        ("3万万", "Unexpected character: 万"),
        ("9e307百万", "Number out of range: 9e307百万"),
    ]);
}

#[test]
fn full_width_text_reads_the_same() {
    values(&[
        ("１＋２", 3.),
        ("（３＊４）", 12.),
        ("3×4", 12.),
        ("3・4", 12.),
        ("12÷4", 3.),
        ("5−2", 3.),
        ("5－3", 2.),
        ("5-3", 2.),
        ("１＋２　×　３", 7.),
        ("max(1、2)", 2.),
        ("1　+　2", 3.),
        ("1\t+\n2", 3.),
        ("\r\n 6 * 7 ", 42.),
    ]);
    // 長音とダッシュは文章に多いので、負号と読まない
    errors(&[("5ー3", "Unexpected character: ー"), ("5―3", "Unexpected character: ―")]);
}

#[test]
fn the_last_answer_is_available_as_ans() {
    assert_eq!(evaluate("ans*ans", Some(3.)), Ok(9.));
    assert_eq!(evaluate("ans+1", Some(41.)), Ok(42.));
    assert_eq!(error("ans+1"), "Unknown name: ans");
}

#[test]
fn results_that_are_not_numbers_are_refused() {
    let not_finite = "Result is not a finite number";
    errors(&[
        ("", "Empty expression"),
        ("   ", "Empty expression"),
        ("1/0", "Division by zero"),
        ("1%0", "Division by zero"),
        ("1/(2-2)", "Division by zero"),
        ("1e308*10", not_finite),
        ("gb^gb", not_finite),
        ("sqrt(-1)", not_finite),
        ("(-8)^0.5", not_finite),
        ("ln(-1)", not_finite),
        ("1e999", "Number out of range: 1e999"),
    ]);
}

/// 溢れた値も数でない値も、次の計算でもっともらしい数に化ける。
#[test]
fn a_broken_step_is_refused_even_if_the_end_looks_fine() {
    let steps = [
        "1/10^400",
        "5/(1e200*1e200)",
        "atan(1e308*10)",
        "min(1, 10^400)",
        "sqrt(-1)^0",
        "sign(exp(1000))",
        "0*(1e308+1e308)",
        "1/(-1e308-1e308)",
    ];
    for input in steps {
        assert_eq!(error(input), "Result is not a finite number", "{input}");
    }
}

#[test]
fn long_or_deep_expressions_are_refused() {
    let nested = |n| "(".repeat(n) + "1" + &")".repeat(n);
    assert_eq!(value(&nested(64)), 1.);
    for deep in [65, 200] {
        assert_eq!(error(&nested(deep)), "Expression is nested too deeply");
    }
    assert_eq!(error(&("1+".repeat(400) + "1")), "Expression is too long");
    // 括弧の無い深い再帰でも、スタックを溢れさせない
    assert_eq!(value(&("-".repeat(498) + "1")), 1.);
    assert_eq!(value(&("1^".repeat(249) + "1")), 1.);
}

#[test]
fn answers_hide_the_noise_of_binary_fractions() {
    for (input, expected) in [
        ("0.1+0.2", "0.3"),
        ("1.1*3", "3.3"),
        ("4.2-0.2", "4"),
        ("0.3/0.1", "3"),
        ("0.1*3", "0.3"),
        ("5.1%2", "1.1"),
        ("1/3", "0.333333333333"),
        ("-0", "0"),
        ("0*-1", "0"),
    ] {
        assert_eq!(number(value(input)), expected, "{input}");
    }
    assert_eq!(describe(value("-0xff")), "-255 (-0xFF, -0b11111111)");
}
