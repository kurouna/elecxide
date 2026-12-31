//! 違う所の中で、書き換えられた行の組を見つける。

use std::ops::{Index, IndexMut};

use constants::compare::{MAX_PAIRING_CELLS, MAX_PAIRING_CHARS, MAX_PAIRING_COST, PAIRING_THRESHOLD};
use diff::Pattern;

use crate::Hunk;

/// 横に並べる 1 段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    Both(usize, usize),
    Old(usize),
    New(usize),
}

/// 縦横に並べた数。続いた 1 つの場所に置く。
struct Grid {
    width: usize,
    cells: Vec<f32>,
}

impl Grid {
    fn new(height: usize, width: usize) -> Self {
        Self { width, cells: vec![0.; height * width] }
    }
}

impl Index<(usize, usize)> for Grid {
    type Output = f32;

    fn index(&self, (x, y): (usize, usize)) -> &f32 {
        &self.cells[x * self.width + y]
    }
}

impl IndexMut<(usize, usize)> for Grid {
    fn index_mut(&mut self, (x, y): (usize, usize)) -> &mut f32 {
        &mut self.cells[x * self.width + y]
    }
}

/// 似た行どうしを、順番を変えずに、全体でいちばん似るように組にする。多すぎて探せないときは、順番どおりに組む。
pub fn pairs(old: &[&str], new: &[&str], hunk: &Hunk) -> Vec<Pair> {
    let (a, b) = (hunk.old.len(), hunk.new.len());
    // どちらかが空なら、組は無い
    let is_small = a > 0 && b > 0 && a.saturating_mul(b) <= MAX_PAIRING_CELLS;
    // 長い行もあるので、文字は 1 度だけ数える
    let count = |lines: &[&str]| lines.iter().map(|line| line.chars().count()).collect::<Vec<_>>();
    let [long, wide] = if is_small {
        [count(&old[hunk.old.clone()]), count(&new[hunk.new.clone()])]
    } else {
        Default::default()
    };
    if !is_small || cost(&long, &wide) > MAX_PAIRING_COST {
        let both = hunk.old.clone().zip(hunk.new.clone()).map(|(x, y)| Pair::Both(x, y));
        let rest = hunk.old.clone().skip(b).map(Pair::Old).chain(hunk.new.clone().skip(a).map(Pair::New));
        return both.chain(rest).collect();
    }
    // 組にした行の、似ている度合いの合計。`best[x][y]` は、x 行目と y 行目から後ろの分
    let mut best = Grid::new(a + 1, b + 1);
    let mut scores = Grid::new(a, b);
    let (left, right) = (&old[hunk.old.clone()], &new[hunk.new.clone()]);
    for (x, old) in left.iter().enumerate().rev() {
        let mut pattern = None;
        for (y, new) in right.iter().enumerate().rev() {
            if may_pair(long[x], wide[y]) {
                let common = pattern.get_or_insert_with(|| Pattern::new(old)).common(new);
                let score = similarity(common, long[x], wide[y]);
                scores[(x, y)] = if score > PAIRING_THRESHOLD { score } else { 0. };
            }
            let together = best[(x + 1, y + 1)] + scores[(x, y)];
            best[(x, y)] = together.max(best[(x + 1, y)]).max(best[(x, y + 1)]);
        }
    }
    let (mut x, mut y) = (0, 0);
    let mut found = Vec::new();
    while x < a && y < b {
        let score = scores[(x, y)];
        if score > 0. && best[(x, y)] == best[(x + 1, y + 1)] + score {
            found.push(Pair::Both(hunk.old.start + x, hunk.new.start + y));
            (x, y) = (x + 1, y + 1);
        } else if best[(x, y)] == best[(x + 1, y)] {
            found.push(Pair::Old(hunk.old.start + x));
            x += 1;
        } else {
            found.push(Pair::New(hunk.new.start + y));
            y += 1;
        }
    }
    let rest = hunk.old.clone().skip(x).map(Pair::Old).chain(hunk.new.clone().skip(y).map(Pair::New));
    found.extend(rest);
    found
}

/// 長さが `a` と `b` の行の、似ている度合い。同じなら 1、共通する文字が無ければ 0。
fn similarity(common: usize, a: usize, b: usize) -> f32 {
    if a + b == 0 { 1. } else { 2. * common as f32 / (a + b) as f32 }
}

/// 長さだけを見て、組になり得るか。共通する文字は、短い方の長さを超えない。
fn may_pair(a: usize, b: usize) -> bool {
    similarity(a.min(b), a, b) > PAIRING_THRESHOLD
}

/// 組を探す手間の見積もり。長さで除ける組は数えない。長すぎる行があれば、探さない。
fn cost(old: &[usize], new: &[usize]) -> usize {
    if old.iter().chain(new).any(|len| *len > MAX_PAIRING_CHARS) {
        return usize::MAX;
    }
    let cells = old.iter().flat_map(|a| new.iter().map(move |b| (*a, *b)));
    cells.filter(|(a, b)| may_pair(*a, *b)).map(|(a, b)| a.div_ceil(u64::BITS as usize) * b).sum()
}
