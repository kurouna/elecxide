//! 本文の見出し。宣言のある言語では構文木から、Markdown では行から求める。

pub(crate) mod markdown;
pub(crate) mod queries;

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

/// 前から順に並べ、包み合いから深さを決める。
fn nested(mut symbols: Vec<Symbol>) -> Vec<Symbol> {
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
fn shown_name(source: &str) -> String {
    let words: Vec<_> = source.split_whitespace().collect();
    words.join(" ").chars().take(OUTLINE_NAME_CHARS).collect()
}
