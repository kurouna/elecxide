//! 元: elecxzy `utils/calc/numbers.test.ts`。

use calc::{Statistics, evaluate, numbers, rewrite};
use proptest::prelude::*;

use crate::apply;

fn found(text: &str) -> Vec<f64> {
    numbers(text).into_iter().map(|n| n.value).collect()
}

#[track_caller]
fn check(text: &str, expected: &[f64]) {
    assert_eq!(found(text), expected, "{text}");
}

fn mapped(text: &str, f: impl Fn(f64) -> f64) -> String {
    let edits = rewrite(text, &numbers(text), |_, v| Some(calc::number(f(v)))).edits;
    apply(text, &edits)
}

#[test]
fn numbers_are_picked_out_of_prose() {
    check("a 10 b 2.5 c", &[10., 2.5]);
    check("1\n2\n3", &[1., 2., 3.]);
    check("1.5\n2.25", &[1.5, 2.25]);
    check(".5\n.25", &[0.5, 0.25]);
    check("300円", &[300.]);
    check("3円", &[3.]);
    check("1,234\n2,000", &[1234., 2000.]);
    check("１０\n２０", &[10., 20.]);
    check("1e3 1e3", &[1000., 1000.]);
    check(".5\n-.5", &[0.5, -0.5]);
    check("😀100😀200", &[100., 200.]);
    check("コーヒー100\n紅茶200", &[100., 200.]);
    for text in ["", "hello", "あいうえお", "--- === +++", "😀😀😀"] {
        check(text, &[]);
    }
}

#[test]
fn a_hyphen_is_a_sign_only_where_a_number_starts() {
    check("-5\n(-5) 10", &[-5., -5., 10.]);
    check("－５\n１０", &[-5., 10.]);
    check("-5\n10", &[-5., 10.]);
    check("-5\n-2.5\n10", &[-5., -2.5, 10.]);
    check("-1,234\n1,234", &[-1234., 1234.]);
    check("-10\n-20", &[-10., -20.]);
    check("2026-09-06 10:30", &[2026., 9., 6., 10., 30.]);
    check("(1)-2", &[1., 2.]);
    check("――100 メール―50", &[100., 50.]);
}

#[test]
fn digits_inside_a_name_are_not_numbers() {
    check("utf8 item2 100", &[100.]);
    check("x1 x2 x3", &[]);
    check("abc3百万 utf8万", &[]);
    // elecxzy は 2 桁目からを数えてしまう
    check("x12 item100 sha256_v10", &[]);
    check("v1.2万", &[2000.]);
}

#[test]
fn a_number_with_a_base_prefix_is_one_value() {
    check("0x39 0b101 0o17 ０ｘＦＦ", &[57., 5., 15., 255.]);
    check("-0x10 (-0b11) 5-0x3", &[-16., -3., 5., 3.]);
    check("0b12 0x68x1 0o18 0xFFg 0x1_0 と 7", &[7.]);
    // elecxzy は 0 と 9 を拾い、`0x40.9` のように壊す
    assert_eq!(mapped("a = 0x39;", |v| v * 1.1), "a = 62.7;");
}

#[test]
fn commas_must_group_exactly_three_digits() {
    check("1,2345", &[1., 2345.]);
    check("12,345,6789", &[12345., 6789.]);
    check("1,234,567", &[1_234_567.]);
    check("1,50万", &[1., 500_000.]);
}

#[test]
fn kanji_magnitudes_are_part_of_the_number() {
    check("売上 3百万円、経費 5千円、雑費 200円", &[3e6, 5000., 200.]);
    check("1,500万 ３百万 -3百万 .5万", &[15e6, 3e6, -3e6, 5000.]);
    check("2.5億 3兆 0.5万", &[2.5e8, 3e12, 5000.]);
    check("１，５００万", &[15e6]);
    check("千葉県の百貨店", &[]);
    check("千葉県に 3 店", &[3.]);
    check("3人目", &[3.]);
    check("3 百万", &[3.]);
    check("合計 3 百万円", &[3.]);
    check("9e307百万 と 5", &[5.]);
}

#[test]
fn the_numbers_in_a_text_can_be_summed() {
    for (text, count, sum, mean) in [
        ("1\n2\n3", 3, 6., 2.),
        ("a 10 b 2.5 c", 2, 12.5, 6.25),
        ("1,234\n2,000", 2, 3234., 1617.),
        ("1.5\n2.25", 2, 3.75, 1.875),
        ("-10\n-20", 2, -30., -15.),
        ("-1,234\n1,234", 2, 0., 0.),
        ("売上 3百万円、経費 5千円、雑費 200円", 3, 3_005_200., 3_005_200. / 3.),
    ] {
        let stats = Statistics::of(&found(text)).expect("numbers");
        assert_eq!((stats.count, stats.sum, stats.mean), (count, sum, mean), "{text}");
    }
    let stats = Statistics::of(&found("0.1 0.2")).expect("numbers");
    assert_eq!(calc::number(stats.sum), "0.3");
}

#[test]
fn only_the_numbers_are_rewritten() {
    let text = "単価　1000、数量　２\n合計（税別）　2000";
    assert_eq!(mapped(text, |v| v * 2.), "単価　2000、数量　4\n合計（税別）　4000");
    assert_eq!(mapped("（予算）３百万円、残り 5千円", |v| v + 1.), "（予算）3000001円、残り 5001円");
    assert_eq!(mapped("個数　１０、価格　２００", |v| v + 1.), "個数　11、価格　201");
    assert_eq!(mapped("3百万円", |v| v * 2.), "6000000円");
    // 値が同じでも、位は数字に開く
    assert_eq!(mapped("3百万", |v| v), "3000000");
}

#[test]
fn numbers_that_stay_the_same_are_not_edited() {
    let symbols = "縦 3 × 横 4\n面積 12 ÷ 2";
    assert_eq!(mapped(symbols, |v| v), symbols);
    let kept = "メモ：単価　1,000 円、税込　1、100 円（概算）";
    assert_eq!(rewrite(kept, &numbers(kept), |_, _| None).edits, []);
    let text = "縦 3 × 横 １２ ÷ 2";
    assert_eq!(rewrite(text, &numbers(text), |_, v| Some(calc::number(v))).edits, []);
    let left = rewrite(text, &numbers(text), |_, _| None);
    assert_eq!((left.edits.len(), left.skipped), (0, 3));
}

proptest! {
    #[test]
    fn a_number_and_its_magnitude_read_as_in_an_expression(
        n in 0u32..1_000_000,
        magnitude in prop::sample::select(vec!["十", "百", "千", "万", "億", "兆", "百万", "千万", "百億"]),
    ) {
        let text = format!("{n}{magnitude}");
        prop_assert_eq!(found(&text), vec![evaluate(&text, None).expect("number")]);
    }

    #[test]
    fn the_order_does_not_change_the_sum(xs in prop::collection::vec(-9999i32..9999, 1..20)) {
        let sum = |xs: &mut dyn Iterator<Item = &i32>| {
            let text: Vec<_> = xs.map(i32::to_string).collect();
            Statistics::of(&found(&text.join("\n"))).map(|s| (s.count, s.sum))
        };
        let expected = Some((xs.len(), f64::from(xs.iter().sum::<i32>())));
        prop_assert_eq!(sum(&mut xs.iter()), expected);
        prop_assert_eq!(sum(&mut xs.iter().rev()), expected);
    }

    #[test]
    fn ranges_are_ordered_and_finite(text in prop_oneof![".{0,80}", "[0-9０９,.eE+ 百万x_-]{0,60}"]) {
        let mut end = 0;
        for n in numbers(&text) {
            prop_assert!(end <= n.range.start && n.range.start < n.range.end && n.value.is_finite());
            prop_assert!(text.get(n.range.clone()).is_some());
            end = n.range.end;
        }
    }
}
