//! elecxzy: src/utils/widthUtils.test.ts, widthUtils.property.test.ts

use std::time::Duration;

use proptest::prelude::*;
use stopwatch::within;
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

/// いくつもの文字で 1 つに見えるものは、途中で分けない。
#[test]
fn a_column_never_falls_inside_a_cluster() {
    for cluster in ["👨‍👩‍👧", "🇯🇵", "👍🏽", "e\u{301}", "か\u{3099}"] {
        let line = format!("a{cluster}b");
        let text = text::Text::from(line.as_str());
        for column in 0..12 {
            let at = byte_at_column(&line, column, 4);
            assert!([0, 1, 1 + cluster.len(), line.len()].contains(&at), "{cluster} {column}: {at}");
            assert_eq!(text.at_column(0, column, 4).0, at, "{cluster} {column}");
        }
    }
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

/// 長い行の遠い桁でも、行の長さに比例する時間で着く。国旗の並びは、どこで切れるかが、並びの始まりで決まる。
#[test]
fn a_far_column_is_reached_in_time() {
    for part in ["a", "あ", "🇯🇵", "👨‍👩‍👧x", "e\u{301}"] {
        let n = 60_000;
        let line = part.repeat(n);
        let text = text::Text::from(format!("x\n{line}\ny").as_str());
        let width = display_width(part, TAB);
        within(Duration::from_secs(2), || {
            for column in [0, width * (n / 2), width * n] {
                let (at, reached) = text.at_column(1, column, TAB);
                assert_eq!((at - 2, reached), (column / width * part.len(), column), "{part}");
                assert_eq!(byte_at_column(&line, column, TAB), at - 2, "{part}");
            }
        });
    }
}

/// 一度に読む量 (4096 バイト) の境を、字やタブがまたいでも、行をまとめて読んだときと同じ所に着く。
#[test]
fn a_letter_across_the_end_of_a_read_is_not_lost() {
    for letter in ["a", "あ", "😀", "\t", "e\u{301}", "👨‍👩‍👧", "🇯🇵"] {
        for before in 4096 - letter.len() - 1..=4097 {
            let line = "x".repeat(before) + letter + letter + "yz";
            let text = text::Text::from(line.as_str());
            for column in before - 1..before + 12 {
                let (at, reached) = text.at_column(0, column, TAB);
                assert_eq!(at, byte_at_column(&line, column, TAB), "{letter:?} {before} {column}");
                assert_eq!(reached, column_at_byte(&line, at, TAB), "{letter:?} {before} {column}");
            }
        }
    }
}
