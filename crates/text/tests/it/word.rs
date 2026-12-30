//! elecxzy: Buffer.test.ts「単語境界」、Buffer.invariants.test.ts「語・文の境界探索」

use constants::text::{WORD_MAX_BYTES, WORD_WINDOW_BYTES};
use proptest::prelude::*;
use text::Text;

#[test]
fn stops_at_word_edges() {
    let t = Text::from("foo, bar-baz\nqux");
    assert_eq!([0, 3, 4, 8, 12].map(|at| t.next_word_end(at)), [3, 8, 8, 12, 16]);
    assert_eq!([16, 13, 12, 5, 4].map(|at| t.prev_word_start(at)), [13, 9, 9, 0, 0]);
}

#[test]
fn japanese_is_split_by_dictionary() {
    let t = Text::from("今日は東京へ行く");
    let mut at = 0;
    let mut words = vec![];
    while at < t.len() {
        let end = t.next_word_end(at);
        words.push(t.slice(at..end).into_owned());
        at = end;
    }
    assert_eq!(words, ["今日", "は", "東京", "へ", "行く"]);
}

#[test]
fn empty_text() {
    let t = Text::default();
    assert_eq!((t.next_word_end(0), t.prev_word_start(0), t.word_range_at(0)), (0, 0, 0..0));
}

#[test]
fn word_range_covers_the_position() {
    let t = Text::from(format!("{} abcdefgh tail", "x".repeat(600)));
    assert_eq!(t.word_range_at(604), 601..609);
    assert_eq!(Text::from("one two\nx").word_range_at(5), 4..7);
}

#[test]
fn crosses_long_runs_without_words() {
    let gap = "- ".repeat(WORD_WINDOW_BYTES);
    let t = Text::from(format!("a{gap}b"));
    assert_eq!(t.next_word_end(1), t.len());
    assert_eq!(t.prev_word_start(t.len() - 1), 0);
}

proptest! {
    #[test]
    fn searches_never_go_the_wrong_way(s in "[a .\n漢字の😀。]{0,60}", at in 0usize..200) {
        let t = Text::from(s);
        let at = t.floor(at);
        prop_assert!((at..=t.len()).contains(&t.next_word_end(at)));
        prop_assert!((0..=at).contains(&t.prev_word_start(at)));
        prop_assert!((at..=t.len()).contains(&t.next_sentence_end(at)));
        prop_assert!((0..=at).contains(&t.prev_sentence_start(at)));
    }
}

/// 一度に調べる長さより長い語でも、語の端まで動く。
#[test]
fn long_words_are_one_word() {
    for len in [WORD_WINDOW_BYTES - 1, WORD_WINDOW_BYTES, WORD_WINDOW_BYTES + 1, WORD_WINDOW_BYTES * 5] {
        let t = Text::from(format!("ab {} cd", "x".repeat(len)));
        assert_eq!(t.next_word_end(2), 3 + len);
        assert_eq!(t.prev_word_start(3 + len), 3);
        assert_eq!(t.word_range_at(3 + len / 2), 3..3 + len);
    }
    // 限りなく長いものでは、途中で止まる
    let t = Text::from("x".repeat(WORD_MAX_BYTES * 3));
    assert!((WORD_MAX_BYTES / 2..=WORD_MAX_BYTES * 2).contains(&t.next_word_end(0)));
}

/// 語が続くかは、`'` や `.` の先の文字で決まる。調べる長さの端がその間に来ても、語を切らない。
#[test]
fn words_joined_by_a_mark_are_not_cut_at_the_edge() {
    let marks = ["'", ".", ":", "\u{2019}", "'\u{301}\u{301}"];
    for (mark, digit) in marks.map(|m| (m, "x")).into_iter().chain([(",", "1"), (".", "1")]) {
        for size in [WORD_WINDOW_BYTES / 2, WORD_WINDOW_BYTES, WORD_WINDOW_BYTES * 2] {
            for near in size - mark.len() - 2..=size + 2 {
                let word = format!("{}{mark}{}", digit.repeat(near), digit.repeat(near));
                let t = Text::from(format!("({word})"));
                let whole = 1..1 + word.len();
                assert_eq!(t.next_word_end(1), whole.end, "{mark:?} {near}");
                assert_eq!(t.prev_word_start(whole.end), whole.start, "{mark:?} {near}");
                for at in [1 + near - 1, 1 + near + mark.len(), whole.end - 1, 1] {
                    assert_eq!(t.word_range_at(at), whole, "{mark:?} {near} {at}");
                }
            }
        }
    }
}

/// 長い本文を小分けに調べても、1 度に全部を調べたときと同じ所で区切る。
fn check_ends(source: &str, ats: impl Iterator<Item = usize>) {
    let t = Text::from(source);
    let segmenter = icu_segmenter::WordSegmenter::new_auto(Default::default());
    let words = |s: &str| {
        let mut start = 0;
        let mut words = vec![];
        for (end, kind) in segmenter.segment_str(s).iter_with_word_type() {
            if kind.is_word_like() {
                words.push(start..end);
            }
            start = end;
        }
        words
    };
    for at in ats.map(|at| t.floor(at)) {
        let near = |s: &str| s.chars().rev().take(12).collect::<Vec<_>>();
        let next = words(&source[at..]).first().map_or(source.len(), |w| at + w.end);
        assert_eq!(t.next_word_end(at), next, "{at} {:?}", near(&source[..next]));
        let last = words(&source[..at]).last().map_or(0, |w| w.start);
        assert_eq!(t.prev_word_start(at), last, "{at} {:?}", near(&source[..at]));
    }
}

/// 句読点の無い、とても長い日本語。英字や数字が混ざっていてもよい。
#[test]
fn long_japanese_is_split_the_same_everywhere() {
    let plain = "今日は東京へ行く予定です";
    for unit in
        [plain, "吾輩は猫である名前はまだ無い", "コンピューターとx86の3.14", "漢字かな交じり文Rust言語"]
    {
        let source = unit.repeat(WORD_WINDOW_BYTES * 3 / unit.len());
        let edges = [WORD_WINDOW_BYTES, WORD_WINDOW_BYTES * 2, source.len()];
        check_ends(
            &source,
            edges.into_iter().flat_map(|edge| edge.saturating_sub(24)..edge.min(source.len())),
        );
    }
}
