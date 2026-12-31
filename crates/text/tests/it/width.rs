//! elecxzy: src/utils/widthUtils.test.ts, widthUtils.property.test.ts

use proptest::prelude::*;
use text::{byte_at_column, column_at_byte, display_width};

const TAB: usize = 4;

#[test]
fn half_and_full_width() {
    assert_eq!(display_width("abc", TAB), 3);
    assert_eq!(display_width("漢字ｶﾅ", TAB), 6);
    assert_eq!(display_width("😀", TAB), 2);
    assert_eq!(display_width("か\u{3099}", TAB), 2);
}

#[test]
fn tabs_stop_at_multiples() {
    assert_eq!(display_width("\t", TAB), 4);
    assert_eq!(display_width("ab\tc", TAB), 5);
    assert_eq!(display_width("abcd\t", TAB), 8);
    assert_eq!(display_width("\t", 0), 1);
}

#[test]
fn column_inside_a_wide_character_is_its_start() {
    assert_eq!(byte_at_column("漢字", 1, TAB), 0);
    assert_eq!(byte_at_column("漢字", 2, TAB), 3);
    assert_eq!(byte_at_column("漢字", 99, TAB), 6);
    assert_eq!(byte_at_column("a\tb", 2, TAB), 1);
}

proptest! {
    #[test]
    fn byte_and_column_round_trip(s in "[a\t漢ｶ😀]{0,20}") {
        for (at, _) in s.char_indices().chain([(s.len(), ' ')]) {
            prop_assert_eq!(byte_at_column(&s, column_at_byte(&s, at, TAB), TAB), at);
        }
    }
}

/// 切ったものと、ちょうど収まったものを見分けられる。
#[test]
fn what_is_cut_short_says_so() {
    let cases = [("", 2, ""), ("あい", 2, "あい"), ("あいう", 2, "あい…"), ("a", 0, "…")];
    for (s, chars, shown) in cases {
        assert_eq!(text::shorten(s, chars), shown, "{s} {chars}");
    }
}
