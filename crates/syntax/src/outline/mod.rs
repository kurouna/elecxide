//! 本文の見出し。宣言のある言語では構文木 (`tree_sitter::outline`) から、Markdown では行から求める。

pub(crate) mod markdown;

use std::cmp::Reverse;
use std::ops::Range;

use constants::syntax::{OUTLINE_MAX, OUTLINE_NAME_CHARS};
use style::Face;

/// 見出しの 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    /// 種類を表す短い語。
    pub kind: &'static str,
    pub face: Face,
    /// 中身を含む全体。
    pub range: Range<usize>,
    /// 0 から始まる深さ。
    pub depth: usize,
}

pub(crate) const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];

/// 段 (1 から)・始まり・名前の並びから。次の、同じか上の段までを、その見出しの中とみなす。`len` は本文の長さ。
pub(crate) fn headings(found: &[(usize, usize, String)], len: usize) -> Vec<Symbol> {
    let end_of = |i: usize| {
        let next = found[i + 1..].iter().find(|(level, ..)| *level <= found[i].0);
        next.map_or(len, |(_, start, _)| *start)
    };
    let symbols = found.iter().enumerate().map(|(i, (level, start, name))| Symbol {
        name: name.clone(),
        kind: HEADINGS[level - 1],
        face: Face::Heading,
        range: *start..end_of(i),
        depth: 0,
    });
    nested(symbols.collect())
}

/// 前から順に並べ、包み合いから深さを決める。
pub(crate) fn nested(mut symbols: Vec<Symbol>) -> Vec<Symbol> {
    symbols.sort_by_key(|s| (s.range.start, Reverse(s.range.end)));
    symbols.dedup_by_key(|s| s.range.clone());
    symbols.truncate(OUTLINE_MAX);
    let mut ends: Vec<usize> = Vec::new();
    for symbol in &mut symbols {
        while ends.pop_if(|end| *end <= symbol.range.start).is_some() {}
        symbol.depth = ends.len();
        ends.push(symbol.range.end);
    }
    symbols
}

/// 見出しに出す名前。改行や続く空白は 1 つの空白にする。
pub(crate) fn shown_name(source: &str) -> String {
    let words: Vec<_> = source.split_whitespace().collect();
    words.join(" ").chars().take(OUTLINE_NAME_CHARS).collect()
}
