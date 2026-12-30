//! 変わった行の中の、違う文字を求める。

use std::ops::Range;

use constants::compare::{MAX_LINE_CHARS, MIN_COMMON_CHARS};
use diff::Change;
use text::grapheme_end;

/// 2 つの行の違う所。それぞれの行の中のバイト位置。長すぎる行は比べない。
///
/// 結合文字や絵文字の並びは、途中で分けない。違う所の間に、たまたま同じ文字が少しだけあっても、続いた 1 つの違いと見なす。
pub fn characters(old: &str, new: &str) -> Option<[Vec<Range<usize>>; 2]> {
    if is_long(old) || is_long(new) {
        return None;
    }
    // ASCII だけなら、文字の番号がそのままバイト位置になる
    if old.is_ascii() && new.is_ascii() {
        return Some(joined(diff::symbols(old.as_bytes(), new.as_bytes())));
    }
    let (x, y) = (graphemes(old), graphemes(new));
    let [a, b] = joined(diff::symbols(&x, &y));
    Some([in_bytes(&x, a), in_bytes(&y, b)])
}

fn is_long(line: &str) -> bool {
    line.len() > MAX_LINE_CHARS && line.chars().nth(MAX_LINE_CHARS).is_some()
}

/// 近い違いをまとめる。片側にだけあるものは、もう片側では空になるので除く。
fn joined(changes: Vec<Change>) -> [Vec<Range<usize>>; 2] {
    let mut found: Vec<[Range<usize>; 2]> = Vec::new();
    for change in changes {
        let next = [change.old, change.new];
        // 足しただけの所をまとめると、変わっていない側の文字まで違うことになる
        let joins = |last: &&mut [Range<usize>; 2]| {
            next[0].start - last[0].end < MIN_COMMON_CHARS
                && last.iter().zip(&next).all(|(last, next)| !(last.is_empty() && next.is_empty()))
        };
        match found.last_mut().filter(joins) {
            Some(last) => last.iter_mut().zip(next).for_each(|(last, next)| last.end = next.end),
            None => found.push(next),
        }
    }
    let (mut a, mut b): (Vec<_>, Vec<_>) = found.into_iter().map(|[a, b]| (a, b)).unzip();
    a.retain(|r| !r.is_empty());
    b.retain(|r| !r.is_empty());
    [a, b]
}

/// 見える文字ごとに分ける。
fn graphemes(s: &str) -> Vec<&str> {
    let mut at = 0;
    let next = || {
        let start = at;
        at = grapheme_end(s, start);
        (start < at).then(|| &s[start..at])
    };
    std::iter::from_fn(next).collect()
}

/// 文字の番号を、バイト位置に直す。
fn in_bytes(items: &[&str], ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    let next = |at: &mut usize, item: &&str| Some(std::mem::replace(at, *at + item.len()));
    let starts: Vec<_> = items.iter().chain([&""]).scan(0, next).collect();
    ranges.into_iter().map(|r| starts[r.start]..starts[r.end]).collect()
}
