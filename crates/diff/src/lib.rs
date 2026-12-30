//! 2 つの並びの違いを求める。何の並びかは知らない。
//!
//! E. W. Myers, "An O(ND) Difference Algorithm and Its Variations" (Algorithmica, 1986) の、場所を取らない方法
//! (4b 節) を、論文から書いた。ほかの実装は写していない。論文に無い工夫は、それぞれのファイルの頭に書く。

mod anchors;
mod lines;
mod myers;
mod numbers;
mod pattern;
mod slide;

use std::ops::Range;

pub use lines::{lines, lines_shown_as};
pub use pattern::Pattern;

/// 違う所。`old` を `new` に置き換える。どちらかが空のこともある。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// 文字のような、そのまま比べられる小さなものの並びの違いを、前から順に。同じなら空。
pub fn symbols<T: Copy + Eq>(old: &[T], new: &[T]) -> Vec<Change> {
    let mut runs = Vec::new();
    let steps = myers::fair_steps(old.len() + new.len());
    myers::matches(old, new, steps, &mut |run| runs.push(run));
    slide::settle(changes(runs, old.len(), new.len()), old, new, |_, _| 0)
}

/// 同じものが続く所。
#[derive(Clone, Copy, Debug)]
struct Run {
    old: usize,
    new: usize,
    len: usize,
}

/// 同じ所の間が、違う所になる。`runs` は順不同でよく、長さの無いものが混じっていてもよい。
fn changes(mut runs: Vec<Run>, old: usize, new: usize) -> Vec<Change> {
    runs.retain(|run| run.len > 0);
    runs.sort_unstable_by_key(|run| run.old);
    let (mut i, mut j) = (0, 0);
    let mut found = Vec::new();
    for run in runs.into_iter().chain([Run { old, new, len: 0 }]) {
        debug_assert!(i <= run.old && j <= run.new, "同じ所が重なっている");
        if (i, j) != (run.old, run.new) {
            found.push(Change { old: i..run.old, new: j..run.new });
        }
        (i, j) = (run.old + run.len, run.new + run.len);
    }
    found
}
