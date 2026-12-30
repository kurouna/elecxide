//! 字下げ。括弧の段を数えて揃える規則が 1 つだけあり、言語の違いは `Dialect` に閉じ込める。

mod dialect;
mod scan;

use std::ops::Range;

use constants::editing::INDENT_SCAN_MAX_BYTES;
use text::{Text, char_width, display_width};

use self::scan::Scanner;
use crate::{Edits, is_blank_line};

pub use self::dialect::Dialect;

/// 字下げに使う空白。
const INDENT: [char; 3] = [' ', '\t', '\u{3000}'];

pub fn indentation(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches(INDENT).len()]
}

fn columns_of(indentation: &str, tab_width: usize) -> i64 {
    display_width(indentation, tab_width) as i64
}

fn make(columns: i64, tab_width: usize, with_tabs: bool) -> String {
    let columns = usize::try_from(columns).unwrap_or(0);
    let tabs = if with_tabs { columns / tab_width } else { 0 };
    "\t".repeat(tabs) + &" ".repeat(columns - tabs * tab_width)
}

/// 行を括弧の段に揃える。文字列とコメントの続きには触らず、空白だけの行は空にする。
///
/// 範囲の途中から始めても、全体を揃えたときと同じになる。
pub fn reindent(text: &Text, lines: Range<usize>, dialect: &'static Dialect, tab_width: usize) -> Edits {
    let tab = tab_width as i64;
    let mut scanner = Scanner::new(dialect);
    for line in 0..lines.start {
        scanner.line(&text.line(line));
    }
    // 段の基準は、直前の行の字下げから取る
    scanner.forget_brackets();
    let context = (0..lines.start).rev().find(|l| !is_blank_line(text, *l));
    let mut columns = context.map_or(0, |line| {
        let line = text.line(line);
        let levels = Scanner::new(dialect).line(&line);
        // 行頭の閉じ括弧の分は、もう字下げに出ている
        (columns_of(indentation(&line), tab_width) + (levels.net - levels.lowest) * tab).max(0)
    });
    let with_tabs = uses_tabs(text, context.into_iter().chain(lines.clone()));
    let mut edits = Vec::new();
    for line in lines {
        let start = text.line_start(line);
        let line = text.line(line);
        let continues = scanner.continues();
        let levels = scanner.line(&line);
        if !continues {
            let was = indentation(&line);
            let (was, new) = if line.trim().is_empty() {
                (&*line, String::new())
            } else {
                (was, make(columns + levels.lowest * tab, tab_width, with_tabs))
            };
            if was != new {
                edits.push((start..start + was.len(), new));
            }
        }
        columns = (columns + levels.net * tab).max(0);
    }
    edits
}

/// 字下げのある行の多くが、タブで始まる。
fn uses_tabs(text: &Text, lines: impl Iterator<Item = usize>) -> bool {
    let mut more_tabs = 0;
    for line in lines.filter(|l| !is_blank_line(text, *l)) {
        match text.char_at(text.line_start(line)) {
            Some('\t') => more_tabs += 1,
            Some(' ') => more_tabs -= 1,
            _ => {}
        }
    }
    more_tabs > 0
}

/// 改行した後の字下げ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewlineIndent {
    /// 新しい行。
    pub inner: String,
    /// 括弧の間で改行したときの、閉じ括弧の行。
    pub closing: String,
}

/// 行を `before` と `after` の間で切ったときの字下げ。`colon` なら、行末の `:` でも深くする。
pub fn newline_indent(
    before: &str,
    after: &str,
    dialect: &'static Dialect,
    colon: bool,
    tab_width: usize,
) -> NewlineIndent {
    let was = indentation(before);
    if before.len() + after.len() > INDENT_SCAN_MAX_BYTES {
        return NewlineIndent { inner: was.into(), closing: was.into() };
    }
    let mut scanner = Scanner::new(dialect);
    let first = scanner.line(before);
    let deeper = first.net - first.lowest + i64::from(colon && scanner.ends_with(b':'));
    let shallower = scanner.rest(after).lowest;
    // 段が変わらなければ、前の行の空白をそのまま写す
    let shifted = |levels: i64| match levels {
        0 => was.to_owned(),
        _ => {
            let columns = columns_of(was, tab_width) + levels * tab_width as i64;
            make(columns, tab_width, !was.is_empty() && was.chars().all(|c| c == '\t'))
        }
    };
    NewlineIndent { inner: shifted(deeper), closing: shifted(deeper + shallower) }
}

/// 行を `columns` 桁だけ右 (負なら左) へずらす。空の行には触らない。
pub fn shift(text: &Text, lines: Range<usize>, columns: i64, tab_width: usize) -> Edits {
    let mut edits = Vec::new();
    for line in lines.filter(|l| !is_blank_line(text, *l)) {
        let start = text.line_start(line);
        let line = text.line(line);
        let was = indentation(&line);
        let new = make(columns_of(was, tab_width).saturating_add(columns), tab_width, was.starts_with('\t'));
        if was != new {
            edits.push((start..start + was.len(), new));
        }
    }
    edits
}

/// どの行からも、行頭の空白を `columns` 桁まで取り除く。字下げの途中から切り取った文字を、行頭から貼れる形にする。
pub fn deindent(s: &str, columns: usize, tab_width: usize) -> String {
    let strip = |line: &str| {
        let was = indentation(line);
        let rest = &line[was.len()..];
        let mut column = 0;
        for (i, c) in was.char_indices() {
            if column >= columns {
                return line[i..].to_owned();
            }
            let next = column + char_width(c, column, tab_width);
            if next > columns {
                // タブの途中なら、残りの桁を空白で補う。全角の空白は割らない
                let kept =
                    if c == '\t' { " ".repeat(next - columns) + &line[i + 1..] } else { line[i..].into() };
                return kept;
            }
            column = next;
        }
        rest.to_owned()
    };
    s.split('\n').map(strip).collect::<Vec<_>>().join("\n")
}
