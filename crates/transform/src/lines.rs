//! 行を単位に、消す・並べ替える。

use std::collections::HashSet;
use std::ops::Range;

use text::{Pattern, SPACES, Text};

use crate::Edits;

/// どの行を残すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// 一致する行だけを残す。
    Keep,
    /// 一致する行を消す。
    Flush,
}

/// 重なった行のうち、どれを消すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duplicates {
    KeepFirst,
    KeepLast,
    /// 隣り合ったものだけを 1 つにする。
    Adjacent,
    /// 最初の 1 つを残す。空の行は、重なっていても消さない。
    KeepBlanks,
}

/// 消す行。本文の最後の改行の後ろは、行に数えない。
///
/// 端が行の途中のとき、範囲の外の文字のせいで消えることはない。`Keep` は範囲に丸ごと入る行だけを調べ、
/// `Flush` は範囲に丸ごと入る一致だけを見る。
pub fn filter_lines(text: &Text, range: Range<usize>, pattern: &Pattern, filter: Filter) -> Vec<usize> {
    let range = text.clip(range);
    let is_removed = |line: &usize| {
        let at = text.line_range(*line);
        // 範囲が行頭で終わるなら、その行には掛かっていない
        if at.start >= range.end || at.is_empty() && at.end == text.len() {
            return false;
        }
        let source = text.line(*line);
        match filter {
            Filter::Keep => {
                let is_whole = at.start >= range.start && at.end <= range.end;
                is_whole && pattern.matches_in(&source).next().is_none()
            }
            Filter::Flush => {
                // 後ろへはみ出す一致も、縮めて収まるなら数える
                let reaches = at.end <= range.end;
                let inside = if reaches { &source[..] } else { &source[..range.end - at.start] };
                let starts = |m: &Range<usize>| at.start + m.start >= range.start;
                let fits = |m: &Range<usize>| {
                    let whole = pattern.captures_at(&source, m.start).and_then(|c| c.get(0));
                    whole.is_some_and(|w| w.start() == m.start)
                };
                pattern.matches_in(inside).any(|m| starts(&m) && fits(&m))
            }
        }
    };
    let lines = text.line_of(range.start)..text.line_of(range.end) + 1;
    lines.filter(is_removed).collect()
}

/// 前にも出てきた行。
pub fn duplicate_lines(text: &Text, lines: Range<usize>, which: Duplicates) -> Vec<usize> {
    let mut seen = HashSet::new();
    let mut is_repeated = |line: &usize| {
        let content = text.line(*line);
        !(which == Duplicates::KeepBlanks && content.is_empty()) && !seen.insert(content)
    };
    match which {
        Duplicates::Adjacent => {
            lines.clone().filter(|l| *l > lines.start && text.line(*l) == text.line(*l - 1)).collect()
        }
        Duplicates::KeepLast => {
            let mut found: Vec<_> = lines.rev().filter(&mut is_repeated).collect();
            found.reverse();
            found
        }
        Duplicates::KeepFirst | Duplicates::KeepBlanks => lines.filter(is_repeated).collect(),
    }
}

/// 改行で終わらない最後の行を消したとき、手前の改行をどうするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LastNewline {
    Keep,
    /// 本文が改行で終わらないままにする。
    Remove,
}

/// 行を改行ごと消す。続いた行は 1 つの編集にまとめる。`lines` は小さい順。
pub fn remove_lines(text: &Text, lines: &[usize], newline: LastNewline) -> Edits {
    let runs = lines.chunk_by(|a, b| a + 1 == *b);
    let range = |run: &[usize]| {
        let (first, last) = (run[0], run[run.len() - 1]);
        let range = if last + 1 < text.line_count() {
            text.line_start(first)..text.line_start(last + 1)
        } else if first > 0 && newline == LastNewline::Remove {
            text.line_range(first - 1).end..text.len()
        } else {
            text.line_start(first)..text.len()
        };
        (range, String::new())
    };
    runs.map(range).collect()
}

/// 並べ替える。行の数は変わらないので、中身の変わる行だけを入れ替える。
pub fn sort_lines(text: &Text, lines: Range<usize>, reverse: bool) -> Edits {
    let ranges: Vec<_> = lines.map(|l| text.line_range(l)).collect();
    let mut sorted: Vec<_> = ranges.iter().map(|r| text.slice(r.clone())).collect();
    sorted.sort_unstable();
    if reverse {
        sorted.reverse();
    }
    let moved = ranges.into_iter().zip(sorted).filter(|(range, new)| text.slice(range.clone()) != *new);
    moved.map(|(range, new)| (range, new.into_owned())).collect()
}

/// 行末の空白を消す。範囲が行の途中で終わるなら、その行の空白は行末のものではないので残す。
pub fn trailing_whitespace(text: &Text, range: Range<usize>) -> Edits {
    let range = text.clip(range);
    let source = text.slice(range.clone());
    let mut start = range.start;
    let mut edits = Edits::new();
    for line in source.split('\n') {
        let kept = line.trim_end_matches(SPACES).len();
        let end = start + line.len();
        if kept < line.len() && matches!(text.char_at(end), None | Some('\n')) {
            edits.push((start + kept..end, String::new()));
        }
        start = end + 1;
    }
    edits
}
