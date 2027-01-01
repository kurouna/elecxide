//! 文章の中の数を拾う、書き換える。

use std::ops::Range;

use crate::format::number;
use crate::literal::{Literal, literal};
use crate::reader::{Reader, is_word, is_word_start};
use crate::{Edits, MAX_SAFE};

#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    pub range: Range<usize>,
    pub value: f64,
}

/// 符号と読める `-` か。`2026-09-06` や `(1)-2` の `-` は違う。
pub(crate) fn is_sign(r: &Reader<'_>) -> bool {
    r.peek() == Some('-') && !r.before().next().is_some_and(|c| is_word(c) || matches!(c, '.' | ')'))
}

/// 前から順に。`utf8` や `0b12` のような名前の中の数字は拾わず、大きすぎて表せない数も拾わない。
pub fn numbers(text: &str) -> Vec<Number> {
    let mut r = Reader::new(text);
    let mut found = Vec::new();
    while let Some(c) = r.peek() {
        if is_word_start(c) {
            r.skip(is_word);
            continue;
        }
        let (start, mut ahead) = (r.at, r);
        let sign = if is_sign(&r) { ahead.bump().map_or(1., |_| -1.) } else { 1. };
        let Some(literal) = literal(&mut ahead, true, false) else {
            r.bump();
            continue;
        };
        let is_name = matches!(literal, Literal::Based { .. }) && ahead.skip(is_word) > 0;
        r = ahead;
        if is_name {
            continue;
        }
        let value = literal.to_f64();
        if value.is_finite() {
            found.push(Number { range: start..r.at, value: sign * value });
        }
    }
    found
}

/// 数だけを書き換える編集。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rewrite {
    /// 書き方の変わる所だけ。
    pub edits: Edits,
    /// 書き直せずに残した数。
    pub skipped: usize,
}

impl Rewrite {
    /// `range` を `with` にする。書き方が同じなら、触らない。
    pub(crate) fn set(&mut self, text: &str, range: Range<usize>, with: String) {
        if crate::reader::normalized(&text[range.clone()]) != with {
            self.edits.push((range, with));
        }
    }
}

/// `text` から拾った `numbers` を、`with` (番目と値から) の書き方にする。`None` なら残す。
pub fn rewrite(
    text: &str,
    numbers: &[Number],
    mut with: impl FnMut(usize, f64) -> Option<String>,
) -> Rewrite {
    let mut out = Rewrite::default();
    for (i, Number { range, value }) in numbers.iter().enumerate() {
        match with(i, *value) {
            Some(with) => out.set(text, range.clone(), with),
            None => out.skipped += 1,
        }
    }
    out
}

/// `text` から拾った `numbers` を、`column` の値にする。`None` と、大きすぎる値は残す。
///
/// 2^53 を超える数は、読んだところで丸まっている。値を変えないなら、書いてあるとおりに残す。
pub fn recompute(text: &str, numbers: &[Number], column: &[Option<f64>]) -> Rewrite {
    rewrite(text, numbers, |i, was| {
        let is_lossy = |v: f64| v == was && v.abs() > MAX_SAFE;
        column.get(i).copied().flatten().filter(|v| v.is_finite() && !is_lossy(*v)).map(number)
    })
}
