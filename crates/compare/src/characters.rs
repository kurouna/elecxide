//! 変わった行の中の、違う文字を求める。

use std::ops::Range;

use constants::compare::{MAX_LINE_CHARS, MIN_COMMON_CHARS};
use diff::Change;

/// 2 つの行の違う所。それぞれの行の中のバイト位置。長すぎる行は比べない。
///
/// 違う所の間に、たまたま同じ文字が少しだけあっても、続いた 1 つの違いと見なす。
pub fn characters(old: &str, new: &str) -> Option<[Vec<Range<usize>>; 2]> {
    if is_long(old) || is_long(new) {
        return None;
    }
    // ASCII だけなら、文字の番号がそのままバイト位置になる
    if old.is_ascii() && new.is_ascii() {
        return Some(joined(diff::symbols(old.as_bytes(), new.as_bytes())));
    }
    let [a, b] = [old, new].map(|s| s.chars().collect::<Vec<_>>());
    let [a, b] = joined(diff::symbols(&a, &b));
    Some([in_bytes(old, a), in_bytes(new, b)])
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

/// 文字の番号を、バイト位置に直す。
fn in_bytes(s: &str, ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    let starts: Vec<_> = s.char_indices().map(|(at, _)| at).chain([s.len()]).collect();
    ranges.into_iter().map(|r| starts[r.start]..starts[r.end]).collect()
}

/// 似ている度合い。同じなら 1、共通する文字が無いか、長すぎて比べないなら 0。
pub fn similarity(old: &str, new: &str) -> f32 {
    if is_long(old) || is_long(new) {
        return 0.;
    }
    if old.is_ascii() && new.is_ascii() {
        return shared(old.as_bytes(), new.as_bytes());
    }
    let [a, b] = [old, new].map(|s| s.chars().collect::<Vec<_>>());
    shared(&a, &b)
}

fn shared<T: Copy + Eq>(old: &[T], new: &[T]) -> f32 {
    let all = old.len() + new.len();
    if all == 0 { 1. } else { 2. * diff::common(old, new) as f32 / all as f32 }
}
