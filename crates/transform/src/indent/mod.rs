//! 字下げ。括弧の段を数えて揃える規則が 1 つだけあり、言語の違いは `Dialect` に閉じ込める。

mod dialect;
mod scan;

use std::ops::Range;

use constants::editing::{INDENT_LOOK_BACK_MAX_BYTES, INDENT_SCAN_MAX_BYTES};
use text::{SPACES, Text, char_width, display_width};

use self::scan::{Levels, Scanner};
use crate::{Edits, is_blank_line};

pub use self::dialect::Dialect;

pub fn indentation(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches(SPACES).len()]
}

fn columns_of(indentation: &str, tab_width: usize) -> i64 {
    display_width(indentation, tab_width) as i64
}

fn make(columns: i64, tab_width: usize, with_tabs: bool) -> String {
    let columns = usize::try_from(columns).unwrap_or(0);
    // 幅の無いタブでは、桁を作れない
    let tabs = columns.checked_div(tab_width).filter(|_| with_tabs).unwrap_or(0);
    "\t".repeat(tabs) + &" ".repeat(columns - tabs * tab_width)
}

/// 行を括弧の段に揃える。文字列とコメントの続きには触らず、空白だけの行は空にする。
///
/// 範囲の途中から始めても、全体を揃えたときと同じになる。`INDENT_LOOK_BACK_MAX_BYTES` より前で始まった文字列と
/// コメントには気付けない。巨大なファイルで Tab を押すたびに、先頭から読み直さないため。
pub fn reindent(text: &Text, lines: Range<usize>, dialect: &'static Dialect, tab_width: usize) -> Edits {
    let tab = tab_width as i64;
    let mut scanner = Scanner::new(dialect);
    let near = text.line_start(lines.start).saturating_sub(INDENT_LOOK_BACK_MAX_BYTES);
    // 字下げを信じてよい、最後の行。文字列とコメントの続きの行頭は、字下げではない
    let mut context = None;
    for line in text.line_of(text.floor(near))..lines.start {
        // 遡れる所が行の途中なら、その行は読まない
        if text.line_start(line) >= near {
            if !scanner.continues() && !is_blank_line(text, line) {
                context = Some(line);
            }
            scanner.line(&text.line(line));
        }
    }
    // 段の基準は、直前の行の字下げから取る
    scanner.forget_brackets();
    let context = context.or_else(|| (0..lines.start).rev().find(|l| !is_blank_line(text, *l)));
    let mut columns = context.map_or(0, |first| {
        let mut scanner = Scanner::new(dialect);
        // 巨大な行は、改行したときと同じく、字下げを写すだけにする
        let mut read = |line: &str| {
            if line.len() > INDENT_SCAN_MAX_BYTES { Levels::default() } else { scanner.line(line) }
        };
        let line = text.line(first);
        let levels = read(&line);
        // 行頭の閉じ括弧の分は、もう字下げに出ている
        let columns = columns_of(indentation(&line), tab_width) + (levels.net - levels.lowest) * tab;
        // その行で始まった文字列やコメントが終わった後にも、括弧がある
        let after: i64 = (first + 1..lines.start).map(|line| read(&text.line(line)).net).sum();
        (columns + after * tab).max(0)
    });
    // 文字列とコメントの続きは字下げではないので、タブか空白かを決めるのにも使わない
    let mut more_tabs: i64 = context.map_or(0, |line| tab_vote(&text.line(line)));
    let mut targets = Vec::new();
    for line in lines {
        let start = text.line_start(line);
        let line = text.line(line);
        let continues = scanner.continues();
        let levels = scanner.line(&line);
        if !continues {
            if line.trim().is_empty() {
                targets.push((start, line.into_owned(), 0));
            } else {
                more_tabs += tab_vote(&line);
                targets.push((start, indentation(&line).to_owned(), columns + levels.lowest * tab));
            }
        }
        columns = (columns + levels.net * tab).max(0);
    }
    let moved = targets.into_iter().filter_map(|(start, was, columns)| {
        let new = make(columns, tab_width, more_tabs > 0);
        (was != new).then(|| (start..start + was.len(), new))
    });
    moved.collect()
}

/// 行頭がタブなら 1、空白なら -1。多い方で字下げを作る。
fn tab_vote(line: &str) -> i64 {
    match line.as_bytes().first() {
        Some(b'\t') => 1,
        Some(b' ') => -1,
        _ => 0,
    }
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
