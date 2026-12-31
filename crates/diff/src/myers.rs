//! 論文の方法。両端から、書き換えの少ない順に道を伸ばし、出会った所で 2 つに分けて繰り返す。
//!
//! 横に `old`、縦に `new` を並べた升目を考える。右へ進むのは消すこと、下へ進むのは足すこと、斜めは同じこと。
//! 斜めの線 `k` は、横 - 縦が `k` の所。`reach[k]` は、その線の上でいちばん先まで進んだ所の横の位置。
//!
//! 論文に無い工夫:
//! - 1 度の探索の手間に上限を付ける。届いたら、`matches_within` はあきらめ、`matches` は、両側から
//!   いちばん進んだ所で 3 つに分ける。
//!   分けたときだけ、違う所が最少とは限らなくなる。
//! - 升目の端に着いた線の外側は、もう先へ進めないので調べない。

use crate::Run;

/// 1 度の探索で、書き換えてみる回数と、同じものをたどる回数の、それぞれの上限。
/// 長さの和が 8,000 までなら、どれほど違っても届かないので、答えは最少になる。
const WORK: usize = 1 << 25;
/// 最少の答えを求めてみるときに、長くても片側からこれだけは書き換えてみる。目印になる行が無くても、これより短いかたまりが
/// 動いただけなら、最少の答えになる。あきらめるまで 10 ms ほど。
const HOPEFUL_STEPS: usize = 1500;
/// 違いが少ないと見て試すときの、片側から書き換える回数の上限。
pub(crate) const NEAR_STEPS: usize = 32;
/// 分けながら比べるときに、長くても片側からこれだけは書き換えてみる。
const FEWEST_STEPS: usize = 256;

/// 分けながら最後まで比べても、全体の手間が長さの 2 乗では増えない、片側から書き換える回数。
pub(crate) fn fair_steps(len: usize) -> usize {
    FEWEST_STEPS.max(WORK / len.max(1))
}

/// 最少の答えを求めてみるときの、片側から書き換える回数。`d` 回までに、`d` の 2 乗ほどの升目を調べる。
pub(crate) fn hopeful_steps(len: usize) -> usize {
    HOPEFUL_STEPS.max(fair_steps(len))
}

/// 同じ所を、順不同で `found` に渡す。片側から `steps` 回書き換えても出会わなければ、進んだ所で分けて続ける。
pub(crate) fn matches<T: Copy + Eq>(old: &[T], new: &[T], steps: usize, found: &mut impl FnMut(Run)) {
    Search { steps, ..Search::default() }.solve(old, new, (0, 0), found);
}

/// 違いが最少になる、同じ所を、順不同で。片側から `steps` 回までの書き換えで求まらなければ `None`。
pub(crate) fn matches_within<T: Copy + Eq>(old: &[T], new: &[T], steps: usize) -> Option<Vec<Run>> {
    let mut runs = Vec::new();
    let mut search = Search { steps, ..Search::default() };
    let found = &mut |run| runs.push(run);
    let Some((a, b, at)) = trimmed(old, new, (0, 0), found) else { return Some(runs) };
    // 初めに出会えれば、分けた両側の書き換えはその半分なので、もう打ち切られることはない
    let (x, y) = search.split(a, b).ok()?;
    search.solve(&a[..x], &b[..y], at, found);
    search.solve(&a[x..], &b[y..], (at.0 + x, at.1 + y), found);
    Some(runs)
}

/// 頭から続く、同じものの数。
pub(crate) fn same_head<T: Copy + Eq>(a: &[T], b: &[T]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}

/// 終わりから続く、同じものの数。
pub(crate) fn same_tail<T: Copy + Eq>(a: &[T], b: &[T]) -> usize {
    a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count()
}

type Rest<'a, T> = (&'a [T], &'a [T], (usize, usize));

/// 両端の同じ所と、1 つしか残らないものを片付ける。まだ探すものがあれば、それを返す。
fn trimmed<'a, T: Copy + Eq>(
    mut a: &'a [T],
    mut b: &'a [T],
    mut at: (usize, usize),
    found: &mut impl FnMut(Run),
) -> Option<Rest<'a, T>> {
    let head = same_head(a, b);
    if head > 0 {
        found(Run { old: at.0, new: at.1, len: head });
        (a, b, at) = (&a[head..], &b[head..], (at.0 + head, at.1 + head));
    }
    let tail = same_tail(a, b);
    if tail > 0 {
        (a, b) = (&a[..a.len() - tail], &b[..b.len() - tail]);
        found(Run { old: at.0 + a.len(), new: at.1 + b.len(), len: tail });
    }
    match (a, b) {
        ([], _) | (_, []) => None,
        ([one], many) | (many, [one]) => {
            if let Some(i) = many.iter().position(|other| other == one) {
                let (x, y) = if a.len() == 1 { (0, i) } else { (i, 0) };
                found(Run { old: at.0 + x, new: at.1 + y, len: 1 });
            }
            None
        }
        _ => Some((a, b, at)),
    }
}

#[derive(Default)]
struct Search {
    /// 1 度の探索で、片側から書き換える回数の上限。
    steps: usize,
    forward: Front,
    backward: Front,
}

impl Search {
    /// `at` は、`a` と `b` の頭の、全体での位置。
    fn solve<'a, T: Copy + Eq>(
        &mut self,
        mut a: &'a [T],
        mut b: &'a [T],
        mut at: (usize, usize),
        found: &mut impl FnMut(Run),
    ) {
        while let Some(rest) = trimmed(a, b, at, found) {
            (a, b, at) = rest;
            // 両端が違い、どちらも空でないので、書き換えは 2 回以上。だから、どちらの側も元より小さくなる
            let (x, y) = match self.split(a, b) {
                Ok(met) => met,
                Err(Cut { from_head: (x, y), from_tail: (u, v) }) => {
                    // 両側とも、進んだ分はもう探してある。間だけを、もう一度探す
                    self.solve(&a[u..], &b[v..], (at.0 + u, at.1 + v), found);
                    (a, b) = (&a[..u], &b[..v]);
                    (x, y)
                }
            };
            let (left, right) = ((&a[..x], &b[..y]), (&a[x..], &b[y..]));
            let middle = (at.0 + x, at.1 + y);
            // 小さい方だけを再帰にすれば、深さは長さの対数で済む
            let (small, small_at);
            if x + y < right.0.len() + right.1.len() {
                (small, small_at) = (left, at);
                (a, b, at) = (right.0, right.1, middle);
            } else {
                (small, small_at) = (right, middle);
                (a, b) = left;
            }
            self.solve(small.0, small.1, small_at, found);
        }
    }

    /// 書き換えのいちばん少ない道が通る所。上限までに見つからなければ、`Err` で、両側のいちばん進んだ所。
    fn split<T: Copy + Eq>(&mut self, a: &[T], b: &[T]) -> Result<(usize, usize), Cut> {
        assert!(a.len().max(b.len()) < i32::MAX as usize, "長すぎる");
        let size = (a.len(), b.len());
        let (n, delta) = (a.len() as isize, a.len() as isize - b.len() as isize);
        let steps = self.steps.min(size.0.midpoint(size.1) + 1);
        let Self { forward, backward, .. } = self;
        forward.clear(steps);
        backward.clear(steps);
        // 書き換えの回数の偶奇は `delta` と同じなので、出会うのは片方の番だけ
        let is_odd = delta % 2 != 0;
        let mut reached = 0;
        for d in 0..=steps as isize {
            if forward.followed + backward.followed > WORK {
                break;
            }
            reached = d;
            let same = |x, y| same_head(&a[x..], &b[y..]);
            let meets = |k, x| is_odd && x + backward.reach(delta - k, d - 1) >= n;
            if let Some(met) = forward.advance(d, size, same, meets) {
                return Ok(met);
            }
            let same = |x, y| same_tail(&a[..size.0 - x], &b[..size.1 - y]);
            let meets = |k, x| !is_odd && x + forward.reach(delta - k, d) >= n;
            if let Some((x, y)) = backward.advance(d, size, same, meets) {
                return Ok((size.0 - x, size.1 - y));
            }
        }
        let [(x, y), (u, v)] = [forward, backward].map(|front| front.farthest(reached));
        let (from_head, from_tail) = ((x, y), (size.0 - u, size.1 - v));
        // 行き違ったら、よく進んだ方だけを使う
        Err(if x <= from_tail.0 && y <= from_tail.1 {
            Cut { from_head, from_tail }
        } else if x + y >= u + v {
            Cut { from_head, from_tail: from_head }
        } else {
            Cut { from_head: from_tail, from_tail }
        })
    }
}

/// 出会う前に打ち切ったときの、両側の道の先。`from_head` は、どちらの並びでも `from_tail` を越えない。
struct Cut {
    from_head: (usize, usize),
    from_tail: (usize, usize),
}

/// 片側から伸ばした道の先。
#[derive(Default)]
struct Front {
    reach: Vec<i32>,
    /// `reach` の中の、線 0 の位置。
    center: isize,
    /// まだ先へ進める線。
    low: isize,
    high: isize,
    /// 同じものをたどった回数。
    followed: usize,
}

impl Front {
    /// 着いていない線。
    const NOWHERE: i32 = -1;

    fn clear(&mut self, steps: usize) {
        if self.reach.len() < 2 * steps + 3 {
            self.reach.resize(2 * steps + 3, 0);
        }
        self.center = steps as isize + 1;
        (self.low, self.high, self.followed) = (isize::MIN, isize::MAX, 0);
    }

    fn at(&self, k: isize) -> usize {
        (self.center + k) as usize
    }

    /// `d` 回までの書き換えで、線 `k` の上を進んだ所。
    fn reach(&self, k: isize, d: isize) -> isize {
        (if k.abs() <= d { self.reach[self.at(k)] } else { Self::NOWHERE }) as isize
    }

    /// `d` 回目の書き換えをし、同じ所を進む。相手の道と出会ったら、その所を返す。
    fn advance(
        &mut self,
        d: isize,
        (n, m): (usize, usize),
        same: impl Fn(usize, usize) -> usize,
        meets: impl Fn(isize, isize) -> bool,
    ) -> Option<(usize, usize)> {
        let edges = [self.at(-d - 1), self.at(d + 1)];
        edges.into_iter().for_each(|edge| self.reach[edge] = Self::NOWHERE);
        // 線の番号の偶奇は、`d` と同じ
        let first = (-d).max(self.low + ((self.low ^ d) & 1));
        let last = d.min(self.high);
        if first > last {
            return None;
        }
        let range = self.at(first)..self.at(last) + 2;
        let mut before = self.reach[range.start - 1];
        let (lines, _) = self.reach[range].as_chunks_mut::<2>();
        for (k, [here, after]) in (first..).step_by(2).zip(lines) {
            // 隣の線から、足すか消すかして移る。先まで進める方を選ぶ
            let x = (before + 1).max(*after) as usize;
            let y = (x as isize - k) as usize;
            let len = same(x, y);
            self.followed += len;
            let (x, y) = (x + len, y + len);
            (*here, before) = (x as i32, *after);
            if meets(k, x as isize) {
                return Some((x, y));
            }
            if y == m {
                self.low = k + 1;
            }
            if x == n {
                self.high = k - 1;
                break;
            }
        }
        None
    }

    /// `d` 回までで、いちばん進んだ所。同じだけ進んだなら、片側だけを読み飛ばしていない方。
    fn farthest(&self, d: isize) -> (usize, usize) {
        let reached = (-d..=d).map(|k| (self.reach(k, d), k)).filter(|(x, _)| *x != Self::NOWHERE as isize);
        let (x, k) = reached.max_by_key(|(x, k)| (2 * x - k, -k.abs())).unwrap_or_default();
        (x as usize, (x - k) as usize)
    }
}
