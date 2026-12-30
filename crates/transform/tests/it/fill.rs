//! 元: elecxzy `keybinds/EmacsCommands.helpers.test.ts` (fill)、`EmacsCommands.wrap.test.ts`、`utils/autoFill.test.ts`

use proptest::prelude::*;
use text::{Text, display_width};
use transform::{Fill, break_line, fill, fill_prefix};

use crate::apply;

fn run(source: &str, how: Fill) -> String {
    let text = Text::from(source);
    apply(source, &fill(&text, 0..text.line_count(), how, 4))
}

fn filled(source: &str, column: usize) -> String {
    run(source, Fill::Column(column))
}

fn sentences(source: &str, column: usize) -> String {
    run(source, Fill::Sentences(column))
}

fn joined(source: &str) -> String {
    run(source, Fill::Join)
}

fn broken(source: &str, column: usize) -> String {
    apply(source, &break_line(&Text::from(source), 0, column, 4))
}

#[test]
fn joining_lines() {
    assert_eq!(joined("Hello\nWorld"), "Hello World");
    assert_eq!(joined("// Hello\n// World"), "// Hello World");
    assert_eq!(joined("日本\n語"), "日本語");
    assert_eq!(joined("a\nあ\nb"), "a あ b");
    assert_eq!(joined("😀\n😀"), "😀😀");
    assert_eq!(joined("    aaa\n  bbb"), "    aaa bbb");
    assert_eq!(joined("aaa  \nbbb"), "aaa bbb");
    // 飾りだけの行は飛ばし、語をくっつけない
    assert_eq!(joined("// Hello\n//\n// World"), "// Hello World");
    // 空の行は段落の区切り
    assert_eq!(joined("a\nb\n\nc\nd\n"), "a b\n\nc d\n");
    assert_eq!(joined("   \n   "), "   \n   ");
}

#[test]
fn filling_to_a_column() {
    assert_eq!(filled("aaa bbb ccc", 7), "aaa bbb\nccc");
    assert_eq!(filled("aaa\nbbb\nccc", 7), "aaa bbb\nccc");
    assert_eq!(filled("hello world", 80), "hello world");
    assert_eq!(filled("   \n  ", 10), "   \n  ");
    assert_eq!(filled("aaaaaaaa", 3), "aaa\naaa\naa");
    assert_eq!(filled("// aaa bbb ccc", 10), "// aaa bbb\n// ccc");
    assert_eq!(filled("あああ　いいい", 6), "あああ\nいいい");
}

#[test]
fn japanese_breaks_between_characters() {
    assert_eq!(filled("日本語の文章を折る", 8), "日本語の\n文章を折\nる");
    // 句読点は行頭に来ない
    assert_eq!(filled("あいう、えお。", 6), "あい\nう、え\nお。");
    // 語とつながった所では折らない。つなぎ直すと空白が入ってしまう
    assert_eq!(filled("これはRustで書く", 10), "これ\nはRustで書\nく");
}

#[test]
fn a_prefix_wider_than_the_column_still_ends() {
    for (source, column, prefix) in [("    abcd", 2, "    "), ("  - abcd", 4, "  - "), ("// あい", 1, "// ")]
    {
        let out = filled(source, column);
        assert!(out.lines().all(|l| l.starts_with(prefix)), "{out:?}");
        let body: String = out.lines().map(|l| &l[prefix.len()..]).collect();
        assert_eq!(body, source[prefix.len()..]);
    }
}

#[test]
fn one_sentence_per_line() {
    assert_eq!(sentences("Hello world. This is fine.", 70), "Hello world.\nThis is fine.");
    assert_eq!(sentences("こんにちは。世界です。", 70), "こんにちは。\n世界です。");
    assert_eq!(sentences("Hello\nworld. This\nis fine.", 70), "Hello world.\nThis is fine.");
    assert_eq!(sentences("aaa bbb ccc ddd. eee.", 7), "aaa bbb\nccc\nddd.\neee.");
    assert_eq!(sentences("// Hello world. Bye.", 70), "// Hello world.\n// Bye.");
    assert_eq!(sentences("  - One. Two.", 70), "  - One.\n  - Two.");
    assert_eq!(joined(&sentences("Hello world. This is fine.", 70)), "Hello world. This is fine.");
}

#[test]
fn prefixes() {
    let prefix = |s: &'static str| &s[..fill_prefix(s)];
    assert_eq!(prefix("  - a"), "  - ");
    assert_eq!(prefix("> > a"), "> ");
    assert_eq!(prefix("//a"), "//");
    assert_eq!(prefix("/* a"), "/* ");
    assert_eq!(prefix("　本文"), "　");
    // 後ろに空白の無い記号は本文
    assert_eq!(prefix("  -5 度"), "  ");
    assert_eq!(prefix("#tag"), "");
}

#[test]
fn breaking_the_line_being_typed() {
    assert_eq!(broken("abc def", 7), "abc def");
    assert_eq!(broken("aaa bbb ccc", 8), "aaa bbb\nccc");
    assert_eq!(broken("> aaa bbb", 6), "> aaa\n> bbb");
    assert_eq!(broken("// aaa bbb", 7), "// aaa\n// bbb");
    assert_eq!(broken("abcdefgh", 5), "abcde\nfgh");
    assert_eq!(broken("ああああ", 4), "ああ\nああ");
    assert_eq!(broken(">>>>>>>> x", 4), ">>>>>>>> x");
    // 打ったばかりの空白は消えない
    assert_eq!(broken("abc def ", 7), "abc def ");
    assert_eq!(broken("aaa bbb ccc ", 8), "aaa bbb\nccc ");
}

fn without_spaces(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

proptest! {
    #[test]
    fn text_is_kept_and_rows_fit(source in "[aab あい、。　.\n]{0,60}", column in 1..20usize) {
        for how in [Fill::Column(column), Fill::Sentences(column), Fill::Join] {
            let out = run(&source, how);
            prop_assert_eq!(without_spaces(&out), without_spaces(&source));
            // 空の行はそのまま残し、中身のある行の末尾には空白を残さない
            prop_assert!(out.split('\n').all(|l| l.trim().is_empty() || l.trim_end() == l), "{out:?}");
        }
        let widest = source.split('\n').map(|l| display_width(&l[..fill_prefix(l)], 4)).max().unwrap_or(0);
        let out = filled(&source, column);
        prop_assert!(out.split('\n').all(|l| l.trim().is_empty() || display_width(l, 4) <= column.max(widest + 2)));
    }

    #[test]
    fn filling_twice_changes_nothing(source in "[ab]{1,4}([ \n][ab]{1,4}){0,12}|[あい、。\n]{1,40}", column in 8..20usize) {
        let once = filled(&source, column);
        prop_assert_eq!(filled(&once, column), once);
    }

    #[test]
    fn unchanged_text_makes_no_edits(source in "[ab 。\n]{0,40}", column in 1..20usize) {
        let text = Text::from(source.as_str());
        for how in [Fill::Column(column), Fill::Sentences(column), Fill::Join] {
            for (range, with) in fill(&text, 0..text.line_count(), how, 4) {
                prop_assert!(text.slice(range.clone()) != with);
                prop_assert!(text.slice(range).trim().is_empty(), "空白のほかは変えない");
            }
        }
    }
}

/// 折れない空白は語の一部。どの空白だけの行でも落ちない。
#[test]
fn unusual_spaces_are_part_of_words() {
    let hard = "\u{a0}";
    for source in [hard.repeat(30), format!("  {}", "\u{2003}".repeat(30)), format!("// {}", hard.repeat(30))]
    {
        let kept = |s: &str| s.chars().filter(|c| *c > '\u{7f}').count();
        assert_eq!(kept(&broken(&source, 10)), 30, "{source:?}");
    }
    let source = format!("aaaa{hard}bbbb cccc");
    assert_eq!(broken(&source, 10), format!("aaaa{hard}bbbb\ncccc"));
}

proptest! {
    #[test]
    fn any_line_can_be_broken(source in "[ \t\u{3000}\u{a0}\u{2003}]{0,20}|[ \t\u{3000}\u{a0}\u{2003}\u{feff}a>#/あ]{0,40}", column in 0..20usize) {
        let _ = broken(&source, column);
        for how in [Fill::Join, Fill::Column(column), Fill::Sentences(column)] {
            let _ = run(&source, how);
        }
    }
}
