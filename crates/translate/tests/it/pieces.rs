//! 元: elecxzy `electron/main/translate/blocks.test.ts`。

use proptest::prelude::*;
use translate::{Piece, pieces};

fn to_translate<'a>(all: &[Piece<'a>]) -> Vec<&'a str> {
    all.iter().filter(|p| matches!(p, Piece::Translate(_))).map(Piece::text).collect()
}

fn joined(all: &[Piece<'_>]) -> String {
    all.iter().map(Piece::text).collect()
}

#[test]
fn text_is_split_at_blank_lines() {
    let text = "\n  Hello.\nWorld.  \n\n\n\tSecond.\n";
    let all = pieces(text, 1200);
    assert_eq!(to_translate(&all), ["Hello.\nWorld.", "Second."]);
    assert_eq!(joined(&all), text);
}

#[test]
fn a_line_of_wide_spaces_is_blank() {
    assert_eq!(to_translate(&pieces("a\n 　\nb", 1200)), ["a", "b"]);
}

#[test]
fn blank_text_has_nothing_to_translate() {
    assert_eq!(pieces("", 1200), []);
    assert_eq!(pieces(" \n\t\n", 1200), [Piece::Keep(" \n\t\n")]);
}

#[test]
fn a_long_block_is_split_between_sentences() {
    let text = "This is a sentence. ".repeat(10);
    let all = pieces(text.trim(), 50);
    let parts = to_translate(&all);
    assert_eq!(parts.len(), 5);
    assert!(parts.iter().all(|p| *p == "This is a sentence. This is a sentence."), "{parts:?}");
    assert_eq!(all.iter().filter(|p| **p == Piece::Join(" ")).count(), 4);
}

#[test]
fn japanese_sentences_are_split_without_spaces() {
    let all = pieces("今日は晴れ。明日は雨。", 6);
    assert_eq!(all, [Piece::Translate("今日は晴れ。"), Piece::Join(""), Piece::Translate("明日は雨。")]);
}

#[test]
fn one_long_sentence_is_cut_between_characters() {
    let all = pieces(&"🚂".repeat(25), 10).iter().map(|p| p.text().chars().count()).collect::<Vec<_>>();
    assert_eq!(all, [10, 0, 10, 0, 5]);
}

#[test]
fn a_newline_left_over_by_a_cut_joins_the_gap() {
    let all = pieces("aaaaaaaaaa\nbbb", 10);
    assert_eq!(all, [Piece::Translate("aaaaaaaaaa"), Piece::Join("\n"), Piece::Translate("bbb")]);
}

fn text() -> impl Strategy<Value = String> {
    let part = prop::sample::select(vec![
        "a", "B", ".", "。", " ", "\t", "\n", "\r", "　", "あ", "漢", "🚂", "!", "?", "word. ",
    ]);
    prop::collection::vec(part, 0..200).prop_map(|parts| parts.concat())
}

proptest! {
    #[test]
    fn nothing_is_lost_and_every_piece_fits(text in text(), limit in 1..40usize) {
        let all = pieces(&text, limit);
        prop_assert_eq!(joined(&all), &*text);
        for part in to_translate(&all) {
            prop_assert!(!part.is_empty() && part.trim() == part && part.chars().count() <= limit, "{:?}", part);
        }
    }

    #[test]
    fn a_joint_is_always_between_two_translations(text in text(), limit in 1..40usize) {
        let all = pieces(&text, limit);
        prop_assert!(all.iter().all(|p| matches!(p, Piece::Translate(_)) || p.text().trim().is_empty()));
        for (i, _) in all.iter().enumerate().filter(|(_, p)| matches!(p, Piece::Join(_))) {
            prop_assert!(i > 0 && matches!(all[i - 1], Piece::Translate(_)));
            prop_assert!(matches!(all.get(i + 1), Some(Piece::Translate(_))));
        }
        prop_assert!(!all.contains(&Piece::Keep("")));
    }
}
