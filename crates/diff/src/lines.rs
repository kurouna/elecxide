//! 行の並びの違い。
//!
//! 同じ書き換えの置き方がいくつもあるときは、字下げの浅い所と空の行で切る。関数を足したのに、
//! 前の関数の閉じ括弧から始まる、といった読みにくい違いにならない。

use std::ops::Range;

use crate::{Change, changes, myers, numbers, slide};

/// 空の行の続く所で、字下げを調べる行の数の上限。
const NEAR: usize = 20;

/// 行の並びの違いを、前から順に。同じなら空。
pub fn lines(old: &[&str], new: &[&str]) -> Vec<Change> {
    // たいていの書き換えは、行に番号を付けるまでもなく求まる
    let runs = myers::matches_if_near(old, new).unwrap_or_else(|| numbers::matches(old, new));
    slide::settle(changes(runs, old.len(), new.len()), old, new, |lines, r: Range<usize>| {
        edge(lines, r.start) + edge(lines, r.end)
    })
}

/// `at` 行目の前で切ることの、読みにくさ。
fn edge(lines: &[&str], at: usize) -> usize {
    if at == 0 || at == lines.len() {
        return 0;
    }
    let depth =
        |line: &&str| (!line.trim_ascii().is_empty()).then(|| line.len() - line.trim_ascii_start().len());
    let below = lines[at..].iter().take(NEAR).find_map(depth).unwrap_or(0);
    let is_joined = depth(&lines[at]).is_some() && depth(&lines[at - 1]).is_some();
    below * 2 + usize::from(is_joined)
}
