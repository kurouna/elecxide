//! 大きくて違いも多く、最少の答えを探しきれないものを、目印で小さく分けてから比べる。
//!
//! 目印は、どちらの側にも 1 度だけ出てくるもの。順番を変えずに、いちばん多く対応させる。
//! 大きなかたまりが動いただけなら、動いていない所に目印が残るので、全部が違うことにはならない。

use crate::effort::{Effort, Stopped};
use crate::{Run, myers};

/// 同じ所を、順不同で。番号は 0 から詰めて付けてあること。
pub(crate) fn matches(old: &[u32], new: &[u32], effort: Effort<'_>) -> Result<Vec<Run>, Stopped> {
    let steps = effort.fair_steps(old.len() + new.len());
    let mut runs = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (x, y) in anchors(old, new) {
        let mut found = |run: Run| runs.push(Run { old: run.old + i, new: run.new + j, ..run });
        myers::matches(&old[i..x], &new[j..y], effort, steps, &mut found)?;
        runs.push(Run { old: x, new: y, len: 1 });
        (i, j) = (x + 1, y + 1);
    }
    let mut found = |run: Run| runs.push(Run { old: run.old + i, new: run.new + j, ..run });
    myers::matches(&old[i..], &new[j..], effort, steps, &mut found)?;
    Ok(runs)
}

/// 1 度だけ出てくるものの位置。ほかは `None`。
fn places(items: &[u32], kinds: usize) -> Vec<Option<u32>> {
    let mut places = vec![None; kinds];
    let mut is_seen = vec![false; kinds];
    for (place, &item) in items.iter().enumerate() {
        let is_again = std::mem::replace(&mut is_seen[item as usize], true);
        places[item as usize] = (!is_again).then_some(place as u32);
    }
    places
}

/// 目印の位置の組を、どちらの側でも前から順に。
fn anchors(old: &[u32], new: &[u32]) -> Vec<(usize, usize)> {
    let kinds = old.iter().chain(new).max().map_or(0, |last| *last as usize + 1);
    let (a, b) = (places(old, kinds), places(new, kinds));
    let pairs = old.iter().filter_map(|&item| Some((a[item as usize]?, b[item as usize]?)));
    let pairs: Vec<_> = pairs.collect();
    // `new` での位置が増えていく、いちばん長い並び。`ends[n]` は、長さ n + 1 の並びのうち、終わりがいちばん前のもの
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![None; pairs.len()];
    for (n, (_, y)) in pairs.iter().enumerate() {
        let len = ends.partition_point(|&end| pairs[end].1 < *y);
        before[n] = len.checked_sub(1).map(|last| ends[last]);
        match ends.get_mut(len) {
            Some(end) => *end = n,
            None => ends.push(n),
        }
    }
    let mut found: Vec<_> = std::iter::successors(ends.last().copied(), |&n| before[n])
        .map(|n| (pairs[n].0 as usize, pairs[n].1 as usize))
        .collect();
    found.reverse();
    found
}
