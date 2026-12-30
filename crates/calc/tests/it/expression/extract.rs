//! 元: elecxzy `utils/calc/extract.test.ts`。

use calc::{evaluate, extract_at};
use proptest::prelude::*;

/// `|` の所の式と、その値。
fn at(marked: &str) -> Option<(String, f64)> {
    let line = marked.replace('|', "");
    let found = extract_at(&line, marked.find('|').expect("|"), None)?;
    Some((line[found.range].to_owned(), found.value))
}

#[track_caller]
fn check(marked: &str, text: &str, value: f64) {
    assert_eq!(at(marked), Some((text.to_owned(), value)), "{marked}");
}

#[test]
fn the_expression_around_the_point_is_found() {
    check("12*4.5|", "12*4.5", 54.);
    check("12*|4.5", "12*4.5", 54.);
    check("|12*4.5", "12*4.5", 54.);
    check("total = 2 + 3|", "2 + 3", 5.);
    check("sqrt(16)|", "sqrt(16)", 4.);
    check("0xff + 1|", "0xff + 1", 256.);
    check("１＋２|", "１＋２", 3.);
    check("-3+10|", "-3+10", 7.);
    check("3-10|", "3-10", -7.);
    check("1.5*2|", "1.5*2", 3.);
    check("0.1+0.2|", "0.1+0.2", 0.1 + 0.2);
    check("x = 10 + 5|", "10 + 5", 15.);
    check("0b1010|", "0b1010", 10.);
}

#[test]
fn the_text_around_it_is_left_out() {
    check("The result is 3 + 4| here", "3 + 4", 7.);
    check("合計 100 * 3| を出す", "100 * 3", 300.);
    check("合計12*2|", "12*2", 24.);
    check("12*2|円", "12*2", 24.);
    check("コーヒー100|", "100", 100.);
    check("😀12*2|😀", "12*2", 24.);
    check("千葉県 と 100 * 3| 個", "100 * 3", 300.);
}

#[test]
fn magnitudes_and_commas_belong_to_the_expression() {
    check("3百万*2|", "3百万*2", 6e6);
    check("3百|万*2", "3百万*2", 6e6);
    check("3百万|*2", "3百万*2", 6e6);
    check("|1,500万*2", "1,500万*2", 3e7);
    check("百貨店の 2+3| 番", "2+3", 5.);
    check("見積 1万 + 5千| 円", "1万 + 5千", 15_000.);
    check("合計 1,000 + 2,310| 円", "1,000 + 2,310", 3310.);
}

#[test]
fn nothing_is_found_where_there_is_no_expression() {
    for marked in ["hello world|", "|", "千葉県|", "絵文字😀|", "total =|"] {
        assert_eq!(at(marked), None, "{marked}");
    }
    // 語が多すぎる行はあきらめる
    let many: Vec<_> = (1..=40).map(|n| n.to_string()).collect();
    assert_eq!(at(&(many.join(" + ") + "|")), None);
}

#[test]
fn ans_is_read_at_point() {
    assert_eq!(extract_at("total = ans*2", 13, Some(42.)).map(|f| f.value), Some(84.));
    assert_eq!(extract_at("total = ans*2", 13, None), None);
}

proptest! {
    #[test]
    fn whatever_is_found_lies_in_the_line(
        line in prop_oneof![".{0,80}", "[1+* a😀.あ-]{0,30}"],
        at in 0usize..200,
    ) {
        if let Some(found) = extract_at(&line, at, None) {
            prop_assert_eq!(evaluate(&line[found.range], None), Ok(found.value));
        }
    }
}
