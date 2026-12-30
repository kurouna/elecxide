//! 読み直したときに書き換える所。

use proptest::prelude::*;
use text::{Difference, Text};

#[test]
fn separate_changes_stay_separate() {
    let text = Text::from("a\nb\nc\nd\n".to_owned());
    let found = text.difference("new\na\nb\nc\nD\n");
    assert_eq!(found, [Difference { old: 0..0, new: 0..4 }, Difference { old: 6..8, new: 10..12 }]);
    assert_eq!(text.difference("a\nb\nc\nd\n"), []);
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
            let edits: Vec<_> = changes.into_iter().map(|c| (c.old, &new[c.new])).collect();
            let mut made = text.clone();
            made.edit(&edits);
            prop_assert_eq!(made.to_string(), new);
        }
    }
}
