//! elecxzy: EmacsCommands.surrogate.test.ts の「1 文字として扱う」を、書記素クラスタに広げたもの。

use proptest::prelude::*;
use text::Text;
use unicode_segmentation::UnicodeSegmentation;

#[test]
fn steps_over_whole_clusters() {
    let family = "👨‍👩‍👧";
    let t = Text::from(format!("a{family}が🇯🇵🇺🇸"));
    let mut at = 0;
    let mut seen = vec![];
    while let Some(next) = t.next_grapheme(at) {
        seen.push(t.slice(at..next).into_owned());
        at = next;
    }
    assert_eq!(seen, ["a", family, "が", "🇯🇵", "🇺🇸"]);
    assert_eq!(t.next_grapheme(t.len()), None);
    assert_eq!(t.prev_grapheme(0), None);
    assert_eq!(Text::default().next_grapheme(0), None);
}

proptest! {
    /// 塊の切れ目がどこにあっても、つながった文字列で数えた境界と一致する。
    #[test]
    fn same_as_the_contiguous_string(
        parts in proptest::collection::vec("[aé\u{301}漢\n👨\u{200D}👩🇯🇵🏽]{0,8}", 1..5),
        pads in proptest::collection::vec(0usize..4, 5),
    ) {
        // 大きな詰め物で piece をまとめさせず、切れ目を部品の間に作る
        let mut t = Text::default();
        let mut s = String::new();
        for (part, pad) in parts.iter().zip(pads) {
            for part in [part.clone(), "x".repeat(pad * 600)] {
                t.replace(t.len()..t.len(), &part);
                s.push_str(&part);
            }
        }
        let bounds: Vec<usize> = s.grapheme_indices(true).map(|(i, _)| i).chain([s.len()]).collect();
        for pair in bounds.windows(2) {
            prop_assert_eq!(t.next_grapheme(pair[0]), Some(pair[1]));
            prop_assert_eq!(t.prev_grapheme(pair[1]), Some(pair[0]));
        }
    }
}
