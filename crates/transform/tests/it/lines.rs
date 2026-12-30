//! 元: elecxzy `utils/lineFilter.test.ts`、`hooks/useSort.dom.test.ts`、`EmacsCommands.whitespace.property.test.ts`

use std::ops::Range;

use proptest::prelude::*;
use text::{Pattern, Text};
use transform::{
    Duplicates, Filter, LastNewline, duplicate_lines, filter_lines, remove_lines, sort_lines,
    trailing_whitespace,
};

use crate::apply;
use Filter::{Flush, Keep};

fn filtered(source: &str, pattern: &str, filter: Filter, range: Range<usize>) -> (String, usize) {
    let text = Text::from(source);
    let lines = filter_lines(&text, range, &Pattern::regexp(pattern, true).expect("valid"), filter);
    (apply(source, &remove_lines(&text, &lines, LastNewline::Keep)), lines.len())
}

fn all(source: &str, pattern: &str, filter: Filter) -> (String, usize) {
    filtered(source, pattern, filter, 0..source.len())
}

#[test]
fn keeping_and_flushing_split_the_lines() {
    let log = "INFO a\nERROR b\nINFO c\nERROR d\n";
    assert_eq!(all(log, "ERROR", Keep), ("ERROR b\nERROR d\n".into(), 2));
    assert_eq!(all(log, "ERROR", Flush), ("INFO a\nINFO c\n".into(), 2));
    assert_eq!(all("a\nb\n", "z", Flush), ("a\nb\n".into(), 0));
    assert_eq!(all("a\nb\n", "z", Keep), ("".into(), 2));
    assert_eq!(all("", "z", Keep).1, 0);
}

#[test]
fn the_end_of_the_text_is_not_an_empty_line() {
    assert_eq!(all("a\n\n\nb\n", "^$", Flush), ("a\nb\n".into(), 2));
    assert_eq!(all("a\nb\n", "^$", Flush).1, 0);
    assert_eq!(all("a\nb\n", "a|b", Keep).1, 0);
    assert_eq!(all("a\nb", "b", Flush).0, "a\n");
    assert_eq!(all("a\nb", "b", Keep).0, "b");
}

#[test]
fn ranges_inside_a_line() {
    let source = "xa x\nxb\nxc x\nxd\n";
    assert_eq!(filtered(source, "z", Keep, 1..10), ("xa x\nxc x\nxd\n".into(), 1));
    assert_eq!(filtered(source, "xa", Flush, 1..source.len()).1, 0);
    assert_eq!(filtered(source, "x", Flush, 1..4), ("xb\nxc x\nxd\n".into(), 1));
    assert_eq!(filtered(source, " x", Flush, 5..10).1, 0);
    let log = "error: timeout\nb\n";
    assert_eq!(filtered(log, "error.*timeout", Flush, 0..5).1, 0);
    assert_eq!(filtered(log, "error.*timeout", Flush, 0..14).1, 1);
    assert_eq!(filtered(log, "err.*", Flush, 0..5).1, 1);
    assert_eq!(filtered(log, "error$", Flush, 0..5).1, 0);
    assert_eq!(filtered("foofoo\nfoo\n", "^foo", Flush, 3..11), ("foofoo\n".into(), 1));
    assert_eq!(filtered("x\nx\nx\n", "x", Flush, 0..4), ("x\n".into(), 2));
    assert_eq!(filtered("a\n\nb\n", "^$", Flush, 0..2).1, 0);
    assert_eq!(filtered("a\nb\nc\n", "z", Keep, 0..3), ("c\n".into(), 2));
    assert_eq!(filtered("a\nb\nc\n", "$", Flush, 0..3), ("c\n".into(), 2));
}

fn deduped(source: &str, which: Duplicates) -> String {
    let text = Text::from(source);
    let end = text.line_count() - usize::from(source.ends_with('\n'));
    let lines = duplicate_lines(&text, 0..end, which);
    apply(source, &remove_lines(&text, &lines, LastNewline::Remove))
}

#[test]
fn duplicates() {
    use Duplicates::{Adjacent, KeepBlanks, KeepFirst, KeepLast};
    assert_eq!(deduped("c\na\nc\nb\na\n", KeepFirst), "c\na\nb\n");
    assert_eq!(deduped("a\nb\na", KeepFirst), "a\nb");
    assert_eq!(deduped("abc\n}\n\nabc", KeepFirst), "abc\n}\n");
    assert_eq!(deduped("a\n\nb\n\n", KeepFirst), "a\n\nb\n");
    assert_eq!(deduped("a\nb\na\n", KeepLast), "b\na\n");
    assert_eq!(deduped("a\na\nb\na\n", Adjacent), "a\nb\na\n");
    assert_eq!(deduped("a\n\nb\n\n", KeepBlanks), "a\n\nb\n\n");
}

#[test]
fn trailing_whitespace_only_at_the_end_of_a_line() {
    let trimmed = |source: &str, range| apply(source, &trailing_whitespace(&Text::from(source), range));
    assert_eq!(trimmed("a \nb\t\n　\nc", 0..11), "a\nb\n\nc");
    // 行の途中で終わる範囲は、語の間の空白を消さない
    assert_eq!(trimmed("aaa   bbb", 0..5), "aaa   bbb");
    assert_eq!(trimmed("a  \nb  ", 0..3), "a\nb  ");
}

fn content() -> impl Strategy<Value = String> {
    "[abx\n\n😀]{0,40}"
}

proptest! {
    #[test]
    fn filters_match_a_line_by_line_model(source in content(), re in prop::sample::select(vec!["x", "^$", "^a", "b$"])) {
        let pattern = Pattern::regexp(re, true).expect("valid");
        let hit = |l: &&str| pattern.matches_in(l.trim_end_matches('\n')).next().is_some();
        let lines: Vec<_> = source.split_inclusive('\n').collect();
        let expected: String = lines.iter().copied().filter(hit).collect();
        prop_assert_eq!(all(&source, re, Keep).0, expected);
        let expected: String = lines.iter().copied().filter(|l| !hit(l)).collect();
        prop_assert_eq!(all(&source, re, Flush).0, expected);
    }

    #[test]
    fn sorting_matches_the_standard_sort(source in content(), reverse: bool) {
        let text = Text::from(source.as_str());
        let mut lines: Vec<_> = source.split('\n').collect();
        lines.sort_unstable();
        if reverse {
            lines.reverse();
        }
        prop_assert_eq!(apply(&source, &sort_lines(&text, 0..text.line_count(), reverse)), lines.join("\n"));
    }
}

proptest! {
    /// 範囲の端が文字の途中でも、消す所は文字の境に載り、範囲に掛かる行に収まる。
    #[test]
    fn ranges_may_end_inside_a_character(source in "[aあ \t\u{3000}\n]{0,24}", a in 0usize..60, b in 0usize..60) {
        let text = Text::from(source.as_str());
        let range = a.min(b)..a.max(b);
        for filter in [Keep, Flush] {
            let pattern = Pattern::regexp("あ|^$", true).expect("valid");
            let whole = text.clip(range.clone());
            let found = filter_lines(&text, range.clone(), &pattern, filter);
            prop_assert_eq!(found, filter_lines(&text, whole, &pattern, filter));
        }
        for (gone, _) in trailing_whitespace(&text, range) {
            prop_assert!(source.get(gone.clone()).is_some_and(|s| !s.is_empty() && s.trim().is_empty()), "{:?}", gone);
        }
    }
}
