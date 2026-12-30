//! elecxzy: src/utils/wrap/computeBreaks.test.ts

use proptest::prelude::*;
use text::{Wrap, display_width, wrap_breaks};
use unicode_segmentation::UnicodeSegmentation;

const TAB: usize = 4;
const NO_START: &str = "、。」）っー々";
const NO_END: &str = "「（(";

fn width(g: &str) -> f32 {
    display_width(g, TAB) as f32
}

fn rows(s: &str, w: usize, rule: Wrap) -> Vec<&str> {
    let breaks = wrap_breaks(s, w as f32, rule, TAB, &width);
    let cuts: Vec<_> = [0].into_iter().chain(breaks).chain([s.len()]).collect();
    cuts.windows(2).map(|c| &s[c[0]..c[1]]).collect()
}

fn chars(s: &str, w: usize) -> Vec<&str> {
    rows(s, w, Wrap::Char)
}

fn words(s: &str, w: usize) -> Vec<&str> {
    rows(s, w, Wrap::Word)
}

fn hangs(row: &str) -> &str {
    row.trim_end_matches([' ', '\t', '\u{3000}'])
}

fn starts_badly(row: &str) -> bool {
    row.starts_with(|c| NO_START.contains(c))
}

#[test]
fn a_prohibited_character_takes_the_one_before_it_along() {
    assert_eq!(chars("あいうえ。", 6), ["あいう", "え。"]);
    assert_eq!(chars("あいう。", 6), ["あい", "う。"]);
}

#[test]
fn an_opening_bracket_is_not_left_at_the_end() {
    assert_eq!(chars("あい「うえ」", 6), ["あい", "「う", "え」"]);
    assert_eq!(chars("ab(cdef", 3), ["ab", "(cd", "ef"]);
}

#[test]
fn endless_prohibited_characters_still_advance() {
    for w in 1..=3 {
        let s = format!("あ{}い", "。".repeat(20));
        assert_eq!(chars(&s, w).concat(), s);
        assert!(chars(&s, w).len() > 1);
    }
}

#[test]
fn spaces_are_ordinary_when_wrapping_by_character() {
    assert_eq!(chars("abcd      ef", 6), ["abcd  ", "    ef"]);
    assert_eq!(chars("abcde fgh", 5), ["abcde", " fgh"]);
}

#[test]
fn tabs_count_from_the_start_of_the_row() {
    assert_eq!(chars("abcde\tx", 6), ["abcde", "\tx"]);
}

#[test]
fn nothing_to_wrap() {
    assert_eq!(chars("", 10), [""]);
    assert_eq!(chars("abc", 0), ["abc"]);
    assert_eq!(chars("abc", 3), ["abc"]);
}

#[test]
fn an_emoji_moves_whole() {
    assert_eq!(chars("ああああ😀。いいいい", 10), ["ああああ", "😀。いいい", "い"]);
}

#[test]
fn words_stay_whole_and_spaces_hang() {
    assert_eq!(words("hello brave new world", 10), ["hello ", "brave new ", "world"]);
    assert_eq!(words("abcdefghijkl xy", 5), ["abcde", "fghij", "kl xy"]);
    assert_eq!(words("日本語のtextです", 10), ["日本語の", "textです"]);
    assert_eq!(words("abcde fgh", 5), ["abcde ", "fgh"]);
    assert_eq!(words("abc defg", 3), ["abc ", "def", "g"]);
    assert_eq!(words("abcde   fgh", 5), ["abcde   ", "fgh"]);
    assert_eq!(words("abcde  ", 5), ["abcde  "]);
}

#[test]
fn a_space_before_a_prohibited_character_does_not_hang() {
    assert_eq!(words("helloworld 。", 10), ["helloworl", "d 。"]);
    assert_eq!(words("hello world 。", 11), ["hello ", "world 。"]);
    assert_eq!(words("helloworld   ）x", 10), ["helloworl", "d   ）x"]);
    assert_eq!(words("helloworld あ", 10), ["helloworld ", "あ"]);
}

fn line() -> impl Strategy<Value = String> {
    let unit = prop_oneof![
        6 => "[a-c]".prop_map(String::from),
        2 => "[a-z]{8,12}".prop_map(String::from),
        4 => prop::sample::select(vec!["あ", "漢", " ", "  ", "\t", "\u{3000}"]).prop_map(String::from),
        4 => prop::sample::select(NO_START.chars().chain(NO_END.chars()).collect::<Vec<_>>())
            .prop_map(String::from),
        2 => prop::sample::select(vec!["😀、", "👨‍👩‍👧。", "が」", "e\u{301}）", "ｶﾞー", "\u{200b}"])
            .prop_map(String::from),
    ];
    prop::collection::vec(unit, 0..60).prop_map(|v| v.concat())
}

proptest! {
    #[test]
    fn rows_join_back_fit_and_keep_graphemes(s in line(), w in 1usize..30, by_word: bool) {
        let rule = if by_word { Wrap::Word } else { Wrap::Char };
        let rows = rows(&s, w, rule);
        prop_assert_eq!(rows.concat(), s.clone());
        let bounds: Vec<_> = s.grapheme_indices(true).map(|(i, _)| i).collect();
        let mut at = 0;
        for row in &rows {
            prop_assert!(!row.is_empty() || s.is_empty());
            prop_assert!(s.is_empty() || bounds.contains(&at));
            at += row.len();
            let shown = if by_word { hangs(row) } else { row };
            prop_assert!(display_width(shown, TAB) <= w || shown.graphemes(true).count() == 1, "{row:?}");
        }
    }

    #[test]
    fn a_row_starts_badly_only_when_it_cannot_be_helped(s in line(), w in 1usize..30) {
        let rows = chars(&s, w);
        for pair in rows.windows(2) {
            if starts_badly(pair[1]) {
                // 手前に、折ってよい境目が 1 つも無い
                let before: Vec<_> = pair[0].graphemes(true).collect();
                let near = &before[before.len().saturating_sub(9)..];
                let ok = near.windows(2).any(|g| {
                    !starts_badly(g[1]) && !g[0].ends_with(|c| NO_END.contains(c))
                        && !text::is_wrap_prohibited(g[0], g[1])
                });
                prop_assert!(!ok || near.len() < before.len(), "{rows:?}");
            }
        }
    }

    #[test]
    fn a_word_is_cut_only_when_the_row_has_no_other_place(s in "[a-c ]{0,60}", w in 1usize..12) {
        for pair in words(&s, w).windows(2) {
            let cut = !pair[0].ends_with(' ') && !pair[1].starts_with(' ');
            prop_assert!(!cut || !hangs(pair[0]).trim_start().contains(' '), "{pair:?}");
        }
    }
}
