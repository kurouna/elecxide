//! 読み直したときに書き換える所。

use constants::text::MAX_DIFFERENCE_LINES;
use proptest::prelude::*;
use text::{Difference, Text};

#[test]
fn separate_changes_stay_separate() {
    let text = Text::from("a\nb\nc\nd\n".to_owned());
    let found = text.difference("new\na\nb\nc\nD\n");
    assert_eq!(found, [Difference { old: 0..0, new: 0..4 }, Difference { old: 6..8, new: 10..12 }]);
    assert_eq!(text.difference("a\nb\nc\nd\n"), []);
}

/// 変わった行は、行の頭から丸ごと返す。後ろが同じでも、行の途中では切らない。
#[test]
fn a_changed_line_is_whole() {
    let of = |old: &str, new: &str| Text::from(old).difference(new);
    let one = |old, new| vec![Difference { old, new }];
    assert_eq!(of("a\nb", "a\nxb"), one(2..3, 2..4));
    assert_eq!(of("a\nxb", "a\nb"), one(2..4, 2..3));
    assert_eq!(of("b\nc", "xb\nc"), one(0..2, 0..3));
    assert_eq!(of("a\nb\nc\n", "a\nxb\nc\n"), one(2..4, 2..5));
    // 1 文字の終わりのバイトだけが同じ
    assert_eq!(of("a\nあ", "a\nも"), one(2..5, 2..5));
    // 新しい方が、元の終わりとちょうど同じ
    assert_eq!(of("xa\n", "a\n"), one(0..3, 0..2));
    assert_eq!(of("a\n", "xa\n"), one(0..2, 0..3));
    assert_eq!(of("x\na\n", "a\n"), one(0..2, 0..0));
    // CR は、行の中身として数える
    assert_eq!(of("a\r\nb\r\n", "a\r\nc\r\n"), one(3..6, 3..6));
    assert_eq!(of("a\nb\n", "a\r\nb\n"), one(0..2, 0..3));
    assert_eq!(of("", "a"), one(0..0, 0..1));
    assert_eq!(of("a", ""), one(0..1, 0..0));
}

/// 改行ばかりの大きな本文では、行ごとには比べない。前と後ろの同じ所は除く。
#[test]
fn too_many_lines_are_one_change() {
    let part = |c: &str| format!("{c}\n").repeat(MAX_DIFFERENCE_LINES / 2 + 1);
    let (old, new) = (format!("top\n{}end\n", part("a")), format!("top\n{}end\n", part("b")));
    let changed = 4..old.len() - 4;
    assert_eq!(Text::from(&*old).difference(&new), [Difference { old: changed.clone(), new: changed }]);
}

/// 前の同じ所と後ろの同じ所が重なるほど、よく似ていても、端を越えない。
#[test]
fn repeated_lines_can_be_removed() {
    let applied = |old: &str, new: &str| {
        let mut text = Text::from(old.to_owned());
        let edits: Vec<_> = text.difference(new).into_iter().map(|c| (c.old, &new[c.new])).collect();
        let size: usize = edits.iter().map(|(old, new)| old.len() + new.len()).sum();
        text.edit(&edits);
        assert_eq!(text.to_string(), new);
        size
    };
    assert_eq!(applied("a\na\na\n", "a\na\n"), 2);
    assert_eq!(applied("a\na\n", "a\na\na\n"), 2);
    assert_eq!(applied("a\r\nb\r\n", "a\r\nb"), 4, "変わった行だけ");
}

/// 何度も編集して細かく分かれた大きな本文でも、変わった行だけを返す。
#[test]
fn a_large_edited_text_is_compared_across_pieces() {
    let mut text = Text::from((0..20_000).map(|i| format!("line {i}\n")).collect::<String>());
    for i in 0..200 {
        let at = text.line_start(i * 97);
        text.edit(&[(at..at, "足した ")]);
    }
    let old = text.to_string();
    assert_eq!(text.difference(&old), []);
    for line in [0, 1, 9_999, 10_000, 19_998, 19_999] {
        let r = text.line_start(line)..text.line_start(line + 1);
        let new = format!("{}changed\n{}", &old[..r.start], &old[r.end..]);
        assert_eq!(
            text.difference(&new),
            [Difference { old: r.clone(), new: r.start..r.start + 8 }],
            "{line}"
        );
    }
}

proptest! {
    /// 求めた所だけを書き換えれば、新しい本文になる。
    #[test]
    fn the_changes_lead_to_the_new_text(old in "[abあ\n]{0,40}", cut in 0usize..40, new in "[abあ\n]{0,40}") {
        let mut text = Text::from(old);
        let at = text.floor(cut);
        text.edit(&[(at..at, "あa")]);
        let old = text.to_string();
        prop_assert_eq!(text.difference(&old), []);
        for new in [new.clone(), format!("{old}{new}"), format!("{new}{old}"), old.replacen('a', &new, 1)] {
            let changes = text.difference(&new);
            prop_assert_eq!(changes.is_empty(), old == new);
            for Difference { old: a, new: b } in &changes {
                for (s, at) in [(&old, a.start), (&old, a.end), (&new, b.start), (&new, b.end)] {
                    prop_assert!(at == 0 || at == s.len() || s[..at].ends_with('\n'), "{at} {changes:?}");
                }
            }
            let edits: Vec<_> = changes.into_iter().map(|c| (c.old, &new[c.new])).collect();
            let mut made = text.clone();
            made.edit(&edits);
            prop_assert_eq!(made.to_string(), new);
        }
    }
}

/// やめるように言われたら、半端な答えを返さない。調べるまでもないものは、聞かずに答える。
#[test]
fn the_search_can_be_stopped() {
    let text = Text::from("a\nb\nc\n");
    assert_eq!(text.difference_until("d\ne\nf\n", &|| true), None);
    assert_eq!(text.difference_until("a\nb\nc\n", &|| true), Some(vec![]));
}

/// 行の途中でも、変わった文字だけを書き換える。文字の途中では切らない。
#[test]
fn edits_touch_only_the_letters_that_changed() {
    let of = |old: &str, new: &'static str| Text::from(old).edits_to(new);
    assert_eq!(of("a\nbcd", "a\nbcd ef"), [(5..5, " ef")]);
    assert_eq!(of("a\nb1d\nx\nc2e", "a\nbd\nx\nc3e"), [(3..4, ""), (9..10, "3")]);
    assert_eq!(of("あ", "も"), [(0..3, "も")]);
    assert_eq!(of("aa", "aaa"), [(2..2, "a")]);
    assert_eq!(of("a", "a"), []);
}

proptest! {
    #[test]
    fn edits_lead_to_the_new_text(old in "[ab\n\u{3042}\u{3082}]{0,24}", new in "[ab\n\u{3042}\u{3082}]{0,24}") {
        let mut whole = old.clone();
        for (range, with) in Text::from(&*old).edits_to(&new).into_iter().rev() {
            whole.replace_range(range, with);
        }
        prop_assert_eq!(whole, new);
    }
}
