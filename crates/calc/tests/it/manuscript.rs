//! 元: elecxzy `utils/calc/manuscript.test.ts`。

use calc::manuscript;
use proptest::prelude::*;

#[test]
fn spaces_are_not_counted_and_sheets_round_up() {
    assert_eq!(manuscript("あい うえ\nお　😀").characters, 6);
    for (chars, sheets) in [(400, 1), (401, 2), (1200, 3)] {
        assert_eq!(manuscript(&"あ".repeat(chars)).sheets, sheets);
    }
}

#[test]
fn blank_lines_separate_paragraphs() {
    for (text, paragraphs) in [
        ("一段落目。\n続き。\n\n二段落目。\n\n\n三段落目。", 3),
        ("一段落目。\n  \n二段落目。", 2),
        ("\n\na\n", 1),
        ("", 0),
        (" \n　\n", 0),
    ] {
        assert_eq!(manuscript(text).paragraphs, paragraphs, "{text:?}");
    }
}

#[test]
fn reading_time_depends_on_the_language() {
    let japanese = manuscript(&"あ".repeat(1200));
    assert_eq!((japanese.is_japanese, japanese.minutes), (true, 3));
    let english = manuscript(&"word ".repeat(400));
    assert_eq!((english.is_japanese, english.minutes), (false, 2));
    assert!(manuscript(&"この記事は TypeScript と Electron の話です。".repeat(20)).is_japanese);
    assert_eq!(manuscript("あ").minutes, 1);
    assert_eq!(manuscript("word").minutes, 1);
    assert_eq!(manuscript("").minutes, 0);
}

#[test]
fn the_line_agrees_in_number() {
    let text = "あ".repeat(800);
    let line = "Manuscript: 800 chars, 2 sheets of 400, 1 paragraph, about 2 min to read (japanese)";
    assert_eq!(manuscript(&text).to_string(), line);
}

proptest! {
    #[test]
    fn joining_two_texts_adds_their_characters(a in ".{0,100}", b in ".{0,100}") {
        let both = manuscript(&format!("{a}{b}")).characters;
        prop_assert_eq!(both, manuscript(&a).characters + manuscript(&b).characters);
    }
}
