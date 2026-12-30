//! 元: elecxzy `keybinds/EmacsCommands.rectangle.test.ts`、`EmacsCommands.rectangle.property.test.ts`

use proptest::prelude::*;
use text::{Text, display_width};
use transform::{Rectangle, TooLarge, insert_rectangle};

use crate::apply;

const TAB: usize = 4;

/// 1 行目の `from` 文字目と、最後の行の `to` 文字目を角とする矩形。
fn rectangle(source: &str, from: usize, to: usize) -> (Text, Rectangle) {
    let text = Text::from(source);
    let byte = |line: usize, n: usize| {
        let content = text.line(line);
        text.line_start(line) + content.char_indices().nth(n).map_or(content.len(), |(at, _)| at)
    };
    let (a, b) = (byte(0, from), byte(text.line_count() - 1, to));
    let rectangle = Rectangle::between(&text, a, b, TAB).expect("short lines");
    (text, rectangle)
}

fn deleted(source: &str, from: usize, to: usize) -> String {
    let (text, r) = rectangle(source, from, to);
    apply(source, &r.delete(&text))
}

fn replaced(source: &str, from: usize, to: usize, with: &str) -> String {
    let (text, r) = rectangle(source, from, to);
    apply(source, &r.replace(&text, with).expect("small"))
}

fn rows(source: &str, from: usize, to: usize) -> Vec<String> {
    let (text, r) = rectangle(source, from, to);
    r.rows(&text).expect("small")
}

/// 差し込んだ結果に、右下の位置の印を付けたもの。
fn inserted(source: &str, at: usize, rows: &[&str]) -> String {
    let (edits, end) = insert_rectangle(&Text::from(source), at, rows, TAB).expect("small");
    let mut s = apply(source, &edits);
    s.insert(end, '|');
    s
}

#[test]
fn deleting_leaves_short_lines_alone() {
    assert_eq!(deleted("abcdef\nx\nghijkl", 1, 3), "adef\nx\ngjkl");
    assert_eq!(deleted("abcdef\nab\nghijkl", 3, 5), "abcf\nab\nghil");
}

#[test]
fn rows_are_padded_unless_the_line_does_not_reach() {
    assert_eq!(rows("abcdef\nx\nghijkl", 1, 3), ["bc", "  ", "hi"]);
    assert_eq!(rows("abcdefg\nx\nhij\nklmnopq", 2, 5), ["cde", "", "j  ", "mno"]);
}

#[test]
fn replacing_pads_short_lines() {
    assert_eq!(replaced("abcdef\nx\nghijkl", 1, 3, "##"), "a##def\nx##\ng##jkl");
    assert_eq!(replaced("abcdef\nab\nghijkl", 3, 5, "##"), "abc##f\nab ##\nghi##l");
    // 幅が無くても、各行へ同じ文字を差し込める
    assert_eq!(replaced("ab\ncd", 1, 1, "-"), "a-b\nc-d");
}

#[test]
fn inserting_puts_the_rows_side_by_side() {
    assert_eq!(inserted("12\n34\n56\n", 1, &["bc", "  ", "hi"]), "1bc2\n3  4\n5hi|6\n");
    // 届かない行は空白で、足りない行は改行で補う
    assert_eq!(inserted("abc\n\nx", 2, &["1", "2", "3", "4"]), "ab1c\n  2\nx 3\n  4|");
    assert_eq!(inserted("", 0, &["a", "b"]), "a\nb|");
}

#[test]
fn duplicating_goes_to_the_right() {
    let duplicated = |source: &str, from, to, count| {
        let (text, r) = rectangle(source, from, to);
        apply(source, &r.duplicate(&text, count).expect("small"))
    };
    assert_eq!(duplicated("abcd\nefgh", 1, 3, 1), "abcbcd\nefgfgh");
    assert_eq!(duplicated("abcd\nefgh", 1, 3, 2), "abcbcbcd\nefgfgfgh");
    // 右の辺に届かない行は形を保ち、行末に空白を残さない。左の辺に届かない行は触らない
    assert_eq!(duplicated("abcd\nef\ng\nhijk", 1, 3, 1), "abcbcd\nef f\ng\nhijijk");
}

#[test]
fn columns_count_wide_characters_and_tabs() {
    assert_eq!(
        rows("ああああ\nabcdefgh", 1, 6),
        ["いいい".replace('い', "あ").chars().take(2).collect(), "cdef".to_owned()]
    );
    assert_eq!(rows("\tab\n0123456", 1, 6), ["ab", "45"]);
}

#[test]
fn too_much_text_is_refused() {
    let long = "x".repeat(200_000);
    let source = format!("{long}\n{}{long}", "\n".repeat(1000));
    let text = Text::from(source.as_str());
    let r = Rectangle::between(&text, 200_000, text.len(), TAB).expect("counted");
    assert_eq!(r.replace(&text, "x"), Err(TooLarge));
    // 行頭から遠すぎる所は、桁を数えない
    let text = Text::from("x".repeat(1_000_000).as_str());
    assert_eq!(Rectangle::between(&text, 0, text.len(), TAB), None);
    assert_eq!(insert_rectangle(&text, text.len(), &["a"], TAB), Err(TooLarge));
}

fn grid() -> impl Strategy<Value = (Vec<String>, usize, usize)> {
    (prop::collection::vec("[ab]{6}", 2..5), 0..=6usize, 0..=6usize)
}

proptest! {
    #[test]
    fn deleting_and_inserting_restores_the_text((lines, a, b) in grid()) {
        let source = lines.join("\n");
        let (text, r) = rectangle(&source, a, b);
        let rows = r.rows(&text).expect("small");
        let without = apply(&source, &r.delete(&text));
        prop_assert!(without.lines().all(|l| l.len() == 6 - r.width()));
        let rows: Vec<_> = rows.iter().map(String::as_str).collect();
        let (edits, _) = insert_rectangle(&Text::from(without.as_str()), a.min(b), &rows, TAB).expect("small");
        prop_assert_eq!(apply(&without, &edits), source);
    }

    #[test]
    fn only_whole_characters_near_the_rectangle_go(
        lines in prop::collection::vec("[aあ\t]{0,6}", 2..5), a in 0..7usize, b in 0..7usize,
    ) {
        let source = lines.join("\n");
        let (text, r) = rectangle(&source, a, b);
        let after = apply(&source, &r.delete(&text));
        prop_assert_eq!(after.split('\n').count(), lines.len());
        for (i, line) in lines.iter().enumerate() {
            let Some(range) = r.range_in(&text, i) else { continue };
            let start = text.line_start(i);
            let left = display_width(&line[..range.start - start], TAB);
            let right = display_width(&line[..range.end - start], TAB);
            prop_assert!(left <= r.columns.start && right <= r.columns.end);
        }
        for row in r.rows(&text).expect("small") {
            prop_assert!(row.is_empty() || row.contains('\t') || display_width(&row, TAB) >= r.width());
        }
    }
}
