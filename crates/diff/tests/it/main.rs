mod effort;
mod lines;
mod pattern;
mod symbols;

use std::ops::Range;

use diff::Change;

fn change(old: Range<usize>, new: Range<usize>) -> Change {
    Change { old, new }
}

/// 前から順で重ならず、空のものは無く、間は同じ。
fn check<T: PartialEq>(old: &[T], new: &[T], found: &[Change]) -> bool {
    let (mut i, mut j) = (0, 0);
    let end = change(old.len()..old.len(), new.len()..new.len());
    for (n, c) in found.iter().chain([&end]).enumerate() {
        let is_apart = n == 0 || n == found.len() || c.old.start > i;
        let is_empty = n < found.len() && c.old.is_empty() && c.new.is_empty();
        if !is_apart
            || is_empty
            || c.old.start < i
            || c.new.start < j
            || old[i..c.old.start] != new[j..c.new.start]
        {
            return false;
        }
        (i, j) = (c.old.end, c.new.end);
    }
    true
}

/// 消すものと足すものの数。
fn size(found: &[Change]) -> usize {
    found.iter().map(|c| c.old.len() + c.new.len()).sum()
}

/// 消すものと足すものの、いちばん少ない数。表を端から埋めて求める。
fn least<T: PartialEq>(old: &[T], new: &[T]) -> usize {
    let mut row: Vec<usize> = (0..=new.len()).collect();
    for (i, a) in old.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, b) in new.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if a == b { corner } else { 1 + above.min(row[j]) };
            corner = above;
        }
    }
    row[new.len()]
}
