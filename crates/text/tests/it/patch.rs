//! 元: elecxzy `core/ChangeLog.test.ts` (shift)。まとめた編集は、後ろから 1 つずつ当てたのと同じになる。

use std::ops::Range;

use constants::text::{MAX_PIECE_BYTES, SPLICE_MAX_EDITS, SPLICE_MAX_GAP};
use proptest::prelude::*;
use text::{Bias, Text};

type Edits = Vec<(Range<usize>, String)>;

fn edit(text: &str, edits: &[(Range<usize>, &str)]) -> (String, text::Patch) {
    let mut t = Text::from(text.to_owned());
    let patch = t.edit(edits);
    assert_eq!(t.structure_errors(), Vec::<String>::new());
    (t.slice(0..t.len()).into_owned(), patch)
}

#[test]
fn positions_follow_the_edits() {
    let (text, patch) = edit("0123456789", &[(1..1, "ab"), (4..7, "X"), (8..9, "")]);
    assert_eq!(text, "0ab123X79");
    let shift = |bias| (0..=10).map(|at| patch.shift(at, bias)).collect::<Vec<_>>();
    assert_eq!(shift(Bias::Before), [0, 1, 4, 5, 6, 7, 7, 7, 8, 8, 9]);
    assert_eq!(shift(Bias::After), [0, 3, 4, 5, 7, 7, 7, 7, 8, 8, 9]);
}

#[test]
fn ranges_follow_unless_they_were_changed() {
    let (_, patch) = edit("0123456789", &[(1..1, "ab"), (4..7, "X")]);
    let shift = |r: Range<usize>| patch.shift_range(&r);
    assert_eq!(shift(0..1), Some(0..1));
    assert_eq!(shift(1..4), Some(3..6));
    assert_eq!(shift(7..9), Some(7..9));
    assert_eq!([shift(0..2), shift(3..5), shift(4..7), shift(5..9)], [None, None, None, None]);
}

#[test]
fn no_edits_change_nothing() {
    let (text, patch) = edit("abc", &[]);
    assert_eq!((text.as_str(), patch.is_empty(), patch.shift(2, Bias::After)), ("abc", true, 2));
}

/// 重ならない編集の並び。
fn edits() -> impl Strategy<Value = (String, Edits)> {
    let text = prop::collection::vec(prop_oneof![Just("a"), Just("\n"), Just("日"), Just("👨‍👩‍👧")], 0..40)
        .prop_map(|v| v.concat());
    let cuts = prop::collection::vec((any::<prop::sample::Index>(), "[xy\n語]{0,4}"), 0..12);
    (text, cuts).prop_map(|(text, cuts)| {
        let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
        let mut at: Vec<_> = cuts.iter().map(|(i, _)| *i.get(&ends)).collect();
        at.sort_unstable();
        let ranges = at.as_chunks::<2>().0.iter().map(|[a, b]| *a..*b);
        let edits = ranges.zip(cuts).map(|(range, (_, with))| (range, with)).collect();
        (text, edits)
    })
}

proptest! {
    #[test]
    fn an_edit_equals_its_changes_from_the_back((text, edits) in edits()) {
        let mut whole = Text::from(text.clone());
        let patch = whole.edit(&edits);
        let mut steps = Text::from(text.clone());
        for (change, (_, with)) in patch.changes().zip(edits.iter().rev()) {
            prop_assert_eq!(steps.line_col(change.start), change.start_at);
            prop_assert_eq!(steps.line_col(change.old_end), change.old_end_at);
            steps.replace(change.start..change.old_end, with);
            prop_assert_eq!(steps.line_col(change.new_end), change.new_end_at);
        }
        prop_assert_eq!(whole.slice(0..whole.len()), steps.slice(0..steps.len()));
        // 位置は、後ろから 1 つずつ移したのと同じ。隣り合う編集の境目は、1 つずつではどちらに付くか決まらない
        if edits.windows(2).any(|w| w[0].0.end == w[1].0.start) {
            return Ok(());
        }
        for at in 0..=text.len() {
            for bias in [Bias::Before, Bias::After] {
                let naive = patch.changes().fold(at, |at, c| match bias {
                    _ if at < c.start => at,
                    Bias::Before if at == c.start => at,
                    _ if at < c.old_end => c.new_end,
                    _ => at - c.old_end + c.new_end,
                });
                prop_assert_eq!(patch.shift(at, bias), naive, "{} {:?}", at, bias);
            }
        }
    }
}

#[test]
fn many_edits_give_the_same_text() {
    let count = constants::text::SPLICE_MAX_EDITS + 5;
    for step in [1, 3] {
        let text = "日\n".repeat(count * step);
        let edits: Vec<_> = (0..count).map(|i| (i * step * 4..i * step * 4 + 3, format!("{i}"))).collect();
        let mut whole = Text::from(text.clone());
        whole.edit(&edits);
        let mut naive = text;
        edits.iter().rev().for_each(|(r, w)| naive.replace_range(r.clone(), w));
        assert_eq!(whole.slice(0..whole.len()), naive);
        assert!(whole.piece_count() < 10);
    }
}

/// 離れた所をたくさん変えても、間の本文は写さない。
#[test]
fn far_edits_do_not_copy_what_lies_between() {
    let gap = "x".repeat(SPLICE_MAX_GAP * 2);
    let source = format!("a{gap}").repeat(SPLICE_MAX_EDITS + 1);
    let edits: Vec<_> =
        (0..=SPLICE_MAX_EDITS).map(|i| i * (gap.len() + 1)).map(|at| (at..at + 1, "b")).collect();
    let mut text = Text::from(source.as_str());
    text.edit(&edits);
    assert_eq!(text.to_string(), source.replace('a', "b"));
    assert!(text.piece_count() > SPLICE_MAX_EDITS, "{}", text.piece_count());
    // 近い所どうしは 1 つにまとめる
    let edits: Vec<_> = (0..1000).map(|i| (i * 3..i * 3 + 1, "b")).collect();
    let mut text = Text::from("a  ".repeat(1000));
    text.edit(&edits);
    assert_eq!((text.to_string(), text.piece_count() < 4), ("b  ".repeat(1000), true));
}

/// 塊をいくつもまたぐ本文でも、編集の行と桁は、1 か所ずつ調べたのと同じ。
#[test]
fn places_are_right_across_chunks() {
    let lines = MAX_PIECE_BYTES / 4;
    let mut text = Text::from("日本\n\n語x\n".repeat(lines));
    // 小さな塊も混ぜる
    for at in (1..40).map(|i| i * 997) {
        text.replace(at..at, "\n入");
    }
    assert!(text.piece_count() > 10);
    for step in [1, 7, 500, MAX_PIECE_BYTES + 1] {
        let ends: Vec<_> =
            (0..=text.len()).step_by(step).map(|at| text.floor(at)).chain([text.len()]).collect();
        let edits: Vec<_> = ends.windows(2).step_by(2).map(|w| (w[0]..w[1], "a\nb")).collect();
        let patch = text.clone().edit(&edits);
        for change in patch.changes() {
            assert_eq!(change.start_at, text.line_col(change.start), "{}", change.start);
            assert_eq!(change.old_end_at, text.line_col(change.old_end), "{}", change.old_end);
        }
    }
}
