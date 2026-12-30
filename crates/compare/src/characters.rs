//! 変わった行の中の、違う文字を求める。

use std::ops::Range;

use constants::compare::{MAX_LINE_CHARS, MIN_COMMON_CHARS};
use imara_diff::{Algorithm, Diff, InternedInput};

/// 2 つの行の違う所。それぞれの行の中のバイト位置。長すぎる行は比べない。
///
/// 違う所の間に、たまたま同じ文字が少しだけあっても、続いた 1 つの違いと見なす。
pub fn characters(old: &str, new: &str) -> Option<[Vec<Range<usize>>; 2]> {
    let (_, diff) = compared(old, new)?;
    let mut found: Vec<[Range<usize>; 2]> = Vec::new();
    for hunk in diff.hunks() {
        let next = [hunk.before, hunk.after].map(|r| r.start as usize..r.end as usize);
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
    let (a, b) = found.into_iter().map(|[a, b]| (a, b)).unzip();
    Some([in_bytes(old, a), in_bytes(new, b)])
}

/// 文字の番号を、バイト位置に直す。片側にだけあるものは、もう片側では空になるので除く。
fn in_bytes(s: &str, ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    let starts: Vec<_> = s.char_indices().map(|(at, _)| at).chain([s.len()]).collect();
    ranges.into_iter().filter(|r| !r.is_empty()).map(|r| starts[r.start]..starts[r.end]).collect()
}

/// 似ている度合い。同じなら 1、共通する文字が無いか、長すぎて比べないなら 0。
pub fn similarity(old: &str, new: &str) -> f32 {
    let Some((input, diff)) = compared(old, new) else { return 0. };
    let all = input.before.len() + input.after.len();
    if all == 0 {
        return 1.;
    }
    let common = input.before.len() - diff.count_removals() as usize;
    2. * common as f32 / all as f32
}

fn compared(old: &str, new: &str) -> Option<(InternedInput<char>, Diff)> {
    let is_long = |s: &str| s.len() > MAX_LINE_CHARS && s.chars().count() > MAX_LINE_CHARS;
    if is_long(old) || is_long(new) {
        return None;
    }
    let mut input = InternedInput::default();
    input.update_before(old.chars());
    input.update_after(new.chars());
    let mut diff = Diff::compute(Algorithm::Myers, &input);
    diff.postprocess_no_heuristic(&input);
    Some((input, diff))
}
