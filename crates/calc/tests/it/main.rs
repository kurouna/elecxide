mod convert;
mod expression;
mod finance;
mod format;
mod golden;
mod manuscript;
mod numbers;
mod random;
mod rewrite;
mod sequence;
mod statistics;
mod theory;

use calc::{Column, Edits};

/// 編集を当てる。
fn apply(text: &str, edits: &Edits) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (range, with) in edits {
        assert!(at <= range.start, "前から順に、重ならない");
        out.push_str(&text[at..range.start]);
        out.push_str(with);
        at = range.end;
    }
    out + &text[at..]
}

/// 値を書き直したもの。どの数にも当てられること。
#[track_caller]
fn all(column: Column) -> Vec<f64> {
    column.expect("column").into_iter().map(|v| v.expect("value")).collect()
}

#[track_caller]
fn assert_close(a: f64, b: f64, within: f64) {
    assert!((a - b).abs() <= within, "{a} と {b}");
}
