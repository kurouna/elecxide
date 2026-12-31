//! 元: elecxzy src/plugins/PluginHost.test.ts、PluginHost.security.test.ts (`applyPluginResult`)。

use std::ops::Range;

use plugin::{Brake, Change, Edit, Input, Output};
use proptest::prelude::*;

use crate::input;

fn edits(edits: &[(Range<usize>, &str)]) -> Output {
    let edit =
        |(range, text): &(Range<usize>, &str)| Edit { range: Some(range.clone()), text: (*text).into() };
    Output { edits: edits.iter().map(edit).collect(), ..Output::default() }
}

fn here(text: &str) -> Output {
    Output { edits: vec![Edit { range: None, text: text.into() }], ..Output::default() }
}

/// 加えた後の本文。`|` が、動いた先のカーソル。
fn applied(change: &Change, input: &Input) -> String {
    let mut text = input.text.clone();
    text.edit(&change.edits);
    let mut s = text.to_string();
    if let Some(cursor) = change.cursor {
        s.insert(text.floor(cursor), '|');
    }
    s
}

#[track_caller]
fn check(before: &str, output: Output, after: &str) -> Change {
    let input = input(before);
    let change = output.check(&input, &Brake::default()).expect("fits");
    assert_eq!(applied(&change, &input), after, "{before:?}");
    change
}

#[test]
fn an_edit_without_a_range_goes_where_the_user_is() {
    check("a|b", here("XY"), "aXY|b");
    check("a¦bc|d", here("X"), "aX|d");
    check("a|bc¦d", here("X"), "aX|d");
    let both =
        Output { edits: vec![here("X").edits.remove(0), edits(&[(0..1, "")]).edits.remove(0)], ..here("") };
    check("ab|c", both, "bX|c");
    let twice = Output { edits: [here("X").edits, here("YZ").edits].concat(), ..here("") };
    check("a|b", twice, "aXYZ|b");
}

#[test]
fn edits_may_come_in_any_order() {
    check("|a b c", edits(&[(4..5, "C"), (0..1, "AA")]), "|AA b C");
    check("a b c|", edits(&[(4..5, "C"), (0..1, "AA")]), "AA b C|");
}

#[test]
fn an_edit_that_does_not_fit_is_refused() {
    for (range, text) in [(0..99, "あい"), (1..3, "あい"), (0..4, "あい"), (6..7, "あい")] {
        let said = edits(&[(range.clone(), "x")])
            .check(&input(&format!("|{text}")), &Brake::default())
            .expect_err("outside");
        assert!(said.contains(&format!("{}..{}", range.start, range.end)), "{said}");
    }
    #[expect(clippy::reversed_empty_ranges, reason = "プラグインは何でも返す")]
    let backwards = 3..0;
    assert!(edits(&[(backwards, "x")]).check(&input("|abcdef"), &Brake::default()).is_err());
    let overlap = edits(&[(0..2, "x"), (1..3, "y")]).check(&input("|abc"), &Brake::default());
    assert_eq!(overlap, Err("The edits overlap".into()));
}

/// 大きな本文の確かめは時間が掛かる。やめるように言われたら、途中でもやめる。
#[test]
fn checking_can_be_stopped() {
    let brake = Brake::default();
    brake.pull();
    assert_eq!(here("X").check(&input("|a"), &brake), Err("It was stopped".into()));
}

/// 全文を 1 つの編集で返されても、違う所を探している間にやめられる。
#[test]
fn one_large_edit_can_be_stopped() {
    let unlike = |seed: u64| -> String {
        let next = |x: &u64| Some(x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1));
        let numbers = std::iter::successors(Some(seed), next).take(300_000);
        numbers.map(|x| format!("{}\n", (x >> 40) % 1000)).collect()
    };
    let (old, new) = (unlike(1), unlike(2));
    let input = Input { text: old.as_str().into(), ..input("|") };
    let brake = Brake::default();
    let puller = brake.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        puller.pull();
    });
    assert_eq!(edits(&[(0..old.len(), &new)]).check(&input, &brake), Err("It was stopped".into()));
}

#[test]
fn an_error_changes_nothing() {
    let output = Output { error: Some("No table here".into()), ..here("X") };
    assert_eq!(output.check(&input("|a"), &Brake::default()), Err("No table here".into()));
}

#[test]
fn an_edit_that_changes_nothing_is_dropped() {
    for (before, output) in [
        ("a|bc", edits(&[(0..3, "abc")])),
        ("a|b\nc", edits(&[(0..4, "ab\r\nc")])),
        ("a|bc", edits(&[(1..1, "")])),
        ("a|b\nc\n", edits(&[(0..5, "ab\nc\n")])),
    ] {
        assert_eq!(output.check(&input(before), &Brake::default()), Ok(Change::default()), "{before:?}");
    }
}

/// 全文を書き直して返しても、変わった所だけの編集になる。ほかのペインやマークが、位置を失わない。
#[test]
fn a_rewritten_text_becomes_small_edits() {
    let change = check(
        "one\ntwo\nth|ree\nfour\n",
        edits(&[(0..19, "ONE\ntwo\nthree\nfive\nfour\n")]),
        "ONE\ntwo\nth|ree\nfive\nfour\n",
    );
    assert_eq!(change.edits, [(0..3, "ONE".into()), (14..14, "five\n".into())]);
    let change = check("|あいう", edits(&[(0..9, "あえう")]), "|あえう");
    assert_eq!(change.edits, [(3..6, "え".into())]);
}

/// 書き直された行の中でも、同じ行と桁に残る。
#[test]
fn the_cursor_stays_at_its_line_and_column() {
    check("ab\nc|d\nef", edits(&[(0..8, "AB\nCD\nEF")]), "AB\nC|D\nEF");
    check("ab\nあい|う\nef", edits(&[(0..15, "AB\nxyz\nEF")]), "AB\nxy|z\nEF");
    check("ab\nabcde|f\n", edits(&[(0..10, "X\nY\n")]), "X\nY|\n");
}

#[test]
fn the_plugin_may_place_the_cursor() {
    let change = check("|ab", Output { cursor: Some(1), mark: Some(3), ..here("XY") }, "X|Yab");
    assert_eq!(change.mark, Some(3));
    check("|ab", Output { cursor: Some(99), ..Output::default() }, "ab|");
}

fn pieces() -> impl Strategy<Value = String> {
    r"([abAB]|あ|い|é|\n|\r\n){0,12}"
}

proptest! {
    /// 確かめを通ったものは、本文に当てられ、書いたとおりの本文になる。
    #[test]
    fn what_passes_fits_the_text(
        text in r"([abAB]|あ|い|é|\n){0,30}",
        cursor in 0usize..40,
        raw in prop::collection::vec((0usize..40, 0usize..40, pieces()), 0..5),
    ) {
        let text = text::Text::from(text);
        let input = Input { cursor: text.floor(cursor), text: text.clone(), ..input("|") };
        let edits = raw.iter().map(|(a, b, with)| Edit { range: Some(*a..*b), text: with.clone() });
        let output = Output { edits: edits.collect(), ..Output::default() };
        let Ok(change) = output.check(&input, &Brake::default()) else { return Ok(()) };
        let mut sorted = raw.clone();
        sorted.sort_by_key(|(a, b, _)| (*a, *b));
        let mut plain = text.to_string();
        for (a, b, with) in sorted.iter().rev() {
            plain.replace_range(*a..*b, &with.replace("\r\n", "\n"));
        }
        prop_assert!(change.edits.windows(2).all(|w| w[0].0.end <= w[1].0.start));
        prop_assert!(change.edits.iter().all(|(r, w)| text.slice(r.clone()) != *w));
        let mut new = text.clone();
        new.edit(&change.edits);
        prop_assert_eq!(new.to_string(), plain);
        if let Some(cursor) = change.cursor {
            prop_assert_eq!(new.floor(cursor), cursor, "動かした先も文字の切れ目");
        }
    }
}
