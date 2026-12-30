//! 違う所を、意味の同じほかの置き方のうち、読みやすい所へずらす。
//!
//! 足しただけ (消しただけ) の所は、前の行と最後の行が同じなら 1 つ上に、最初の行と次の行が同じなら 1 つ下に置いても、
//! 同じ書き換えになる。

use std::ops::Range;

use crate::Change;

/// ずらして調べる長さの上限。同じ行ばかりの大きなファイルで、違う所ごとに端まで行かないため。
const REACH: usize = 1000;

/// ずらすと隣の違う所に届くものは、つないで 1 つにする。残りは `cost` のいちばん小さい置き方、同じなら後ろを選ぶ。
/// `cost` には、足した (消した) 側の並びと、その中の範囲を渡す。
pub(crate) fn settle<T: Eq>(
    changes: Vec<Change>,
    old: &[T],
    new: &[T],
    cost: impl Fn(&[T], Range<usize>) -> usize,
) -> Vec<Change> {
    let mut done: Vec<Change> = Vec::with_capacity(changes.len());
    let mut rest = changes.into_iter().peekable();
    while let Some(mut now) = rest.next() {
        let (up, down) = loop {
            let above = now.old.start - done.last().map_or(0, |last| last.old.end);
            let up = slack(&now, old, new, |items, r, i| {
                i < above && items[r.start - 1 - i] == items[r.end - 1 - i]
            });
            if let Some(last) = done.pop_if(|_| up == above) {
                now = Change { old: last.old.start..now.old.end - up, new: last.new.start..now.new.end - up };
                continue;
            }
            let below = rest.peek().map_or(old.len(), |next| next.old.start) - now.old.end;
            let down =
                slack(&now, old, new, |items, r, i| i < below && items[r.start + i] == items[r.end + i]);
            if let Some(next) = rest.next_if(|_| down == below) {
                now = Change {
                    old: now.old.start + down..next.old.end,
                    new: now.new.start + down..next.new.end,
                };
                continue;
            }
            break (up, down);
        };
        if up + down > 0 {
            let (items, r) = if now.old.is_empty() { (new, &now.new) } else { (old, &now.old) };
            let first = r.start - up;
            let costs = (0..=up + down).rev().map(|i| (cost(items, first + i..first + i + r.len()), i));
            let to = costs.min_by_key(|(cost, _)| *cost).map_or(up, |(_, i)| i);
            let shift = |r: Range<usize>| r.start - up + to..r.end - up + to;
            now = Change { old: shift(now.old), new: shift(now.new) };
        }
        done.push(now);
    }
    done
}

/// ずらせる長さ。両側にある違いは、ずらすと組が変わるので動かさない。
fn slack<T>(
    change: &Change,
    old: &[T],
    new: &[T],
    can_move: impl Fn(&[T], &Range<usize>, usize) -> bool,
) -> usize {
    let (items, range) = match (change.old.is_empty(), change.new.is_empty()) {
        (true, false) => (new, &change.new),
        (false, true) => (old, &change.old),
        _ => return 0,
    };
    (0..REACH).take_while(|i| can_move(items, range, *i)).count()
}
