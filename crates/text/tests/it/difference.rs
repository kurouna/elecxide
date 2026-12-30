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
