//! 選択を意味のまとまりへ 1 段ずつ広げる。

use std::ops::Range;
use std::sync::LazyLock;

use constants::editing::EXPAND_SCAN_BYTES;
use text::{Pattern, Text};

use crate::{indentation, is_blank_line};

/// `current` を含む、次に大きいまとまり。
///
/// 語、括弧の中と括弧ごと、引用符の中と引用符ごと、色や数や URL、行、同じ深さの行の並び、本文全体の中から選ぶ。
pub fn expand(text: &Text, current: Range<usize>) -> Option<Range<usize>> {
    let line = text.line_range(text.line_of(current.start));
    let mut found = vec![
        text.word_range_at(text.floor(current.start.midpoint(current.end))),
        line.clone(),
        line.start..text.next_grapheme(line.end).unwrap_or(line.end),
        0..text.len(),
    ];
    let near = text.floor(current.start.saturating_sub(EXPAND_SCAN_BYTES))
        ..text.ceil((current.end + EXPAND_SCAN_BYTES).min(text.len()));
    let around = text.slice(near.clone());
    let inner = current.start - near.start..current.end - near.start;
    for pair in [(b'(', b')'), (b'[', b']'), (b'{', b'}')] {
        for outer in brackets(around.as_bytes(), &inner, pair) {
            let outer = near.start + outer.start..near.start + outer.end;
            found.extend([outer.start + 1..outer.end - 1, outer]);
        }
    }
    if line.len() <= EXPAND_SCAN_BYTES {
        let s = text.slice(line.clone());
        let tokens = TOKENS.iter().flat_map(|p| p.matches_in(&s));
        let inside = quotes(&s).into_iter().chain(tokens);
        found.extend(inside.map(|r| line.start + r.start..line.start + r.end));
    }
    found.extend(same_depth(text, text.line_of(current.start)));
    let is_wider =
        |r: &Range<usize>| r.start <= current.start && r.end >= current.end && r.len() > current.len();
    found.into_iter().filter(is_wider).min_by_key(|r| (r.len(), std::cmp::Reverse(r.start)))
}

/// 色、数、URL。
static TOKENS: LazyLock<Vec<Pattern>> = LazyLock::new(|| {
    [r"#[0-9a-fA-F]{3,8}\b", r"\d+", r#"https?://[^\s"'()\[\]{}<>]+"#]
        .into_iter()
        .filter_map(|p| Pattern::regexp(p, true).ok())
        .collect()
});

/// `inner` の始まりにある括弧と、`inner` を囲むいちばん内側の括弧。閉じる方まで含めて `inner` を収めるもの。
fn brackets(s: &[u8], inner: &Range<usize>, (open, close): (u8, u8)) -> Vec<Range<usize>> {
    let mut depth = 0;
    let around = s[..inner.start].iter().rposition(|c| {
        depth += i32::from(*c == close) - i32::from(*c == open);
        depth < 0
    });
    let here = (s.get(inner.start) == Some(&open)).then_some(inner.start);
    let closed = |start: usize| {
        let mut depth = 0;
        let len = s[start..].iter().position(|c| {
            depth += i32::from(*c == open) - i32::from(*c == close);
            depth == 0
        })?;
        Some(start..start + len + 1).filter(|r| r.end >= inner.end)
    };
    here.into_iter().chain(around).filter_map(closed).collect()
}

/// 行の中の引用符の、中身と全体。
fn quotes(line: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    for quote in ['"', '\'', '`'] {
        let mut opened = None;
        let mut escaped = false;
        for (i, c) in line.char_indices() {
            if c == quote && !escaped {
                match opened.take() {
                    None => opened = Some(i),
                    Some(start) => found.extend([start + 1..i, start..i + 1]),
                }
            }
            escaped = c == '\\' && !escaped;
        }
    }
    found
}

/// 空行と、より浅い行で区切られた行の並び。
fn same_depth(text: &Text, line: usize) -> Option<Range<usize>> {
    if is_blank_line(text, line) {
        return None;
    }
    let depth = |line| indentation(&text.line(line)).chars().count();
    let own = depth(line);
    let belongs = |l: &usize| !is_blank_line(text, *l) && depth(*l) >= own;
    let first = (0..line).rev().take_while(belongs).last().unwrap_or(line);
    let last = (line + 1..text.line_count()).take_while(belongs).last().unwrap_or(line);
    Some(text.line_start(first)..text.line_range(last).end)
}
