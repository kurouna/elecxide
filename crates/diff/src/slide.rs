//! 違う所を、意味の同じほかの置き方のうち、読みやすい所へずらす。
//!
//! 足しただけ (消しただけ) の所は、前の行と最後の行が同じなら 1 つ上に、最初の行と次の行が同じなら 1 つ下に置いても、
//! 同じ書き換えになる。

use std::ops::Range;

use crate::Change;

/// ずらして調べる長さの上限。同じ行ばかりの大きなファイルで、違う所ごとに端まで行かないため。
const REACH: usize = 1000;

/// どちらかをずらせば隣とつながるものは、つないで 1 つにする。残りは `cost` のいちばん小さい置き方、同じなら後ろを選ぶ。
/// `cost` には、足した所なら真、消した所なら偽と、その範囲を渡す。
pub(crate) fn settle<T: Eq>(
    changes: Vec<Change>,
    old: &[T],
    new: &[T],
    cost: impl Fn(bool, Range<usize>) -> usize,
) -> Vec<Change> {
    // 置いた違いと、そこからまだ下へずらせる長さ
    let mut done: Vec<(Change, usize)> = Vec::with_capacity(changes.len());
    let mut rest = changes.into_iter().peekable();
    while let Some(mut now) = rest.next() {
        let up = loop {
            let above = now.old.start - done.last().map_or(0, |(last, _)| last.old.end);
            let up = slack(&now, old, new, |items, r, i| {
                i < above && items[r.start - 1 - i] == items[r.end - 1 - i]
            });
            // 上の違いも下へずらせるので、合わせて届けばよい
            let Some((last, _)) = done.pop_if(|(_, down)| up + *down >= above) else { break up };
            let down = above - up;
            now = Change {
                old: last.old.start + down..now.old.end - up,
                new: last.new.start + down..now.new.end - up,
            };
        };
        let below = rest.peek().map_or(old.len(), |next| next.old.start) - now.old.end;
        let down = slack(&now, old, new, |items, r, i| i < below && items[r.start + i] == items[r.end + i]);
        let is_added = now.old.is_empty();
        let r = if is_added { &now.new } else { &now.old };
        let first = r.start - up;
        let costs = (0..=up + down).rev().map(|i| (cost(is_added, first + i..first + i + r.len()), i));
        let to = if up + down > 0 { costs.min_by_key(|(cost, _)| *cost).map_or(up, |(_, i)| i) } else { up };
        let shift = |r: Range<usize>| r.start - up + to..r.end - up + to;
        done.push((Change { old: shift(now.old), new: shift(now.new) }, up + down - to));
    }
    done.into_iter().map(|(change, _)| change).collect()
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
