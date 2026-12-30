//! 違う所の中で、書き換えられた行の組を見つける。

use constants::compare::{MAX_PAIRING_CELLS, MAX_PAIRING_COST, PAIRING_THRESHOLD};

use crate::Hunk;
use crate::characters::similarity;

/// 横に並べる 1 段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    Both(usize, usize),
    Old(usize),
    New(usize),
}

/// 似た行どうしを、順番を変えずに、全体でいちばん似るように組にする。多すぎて探せないときは、順番どおりに組む。
pub fn pairs(old: &[&str], new: &[&str], hunk: &Hunk) -> Vec<Pair> {
    let (a, b) = (hunk.old.len(), hunk.new.len());
    let is_small = a * b <= MAX_PAIRING_CELLS;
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
    let mut best = vec![vec![0_f32; b + 1]; a + 1];
    let mut scores = vec![vec![0_f32; b]; a];
    let (left, right) = (&old[hunk.old.clone()], &new[hunk.new.clone()]);
    for (x, old) in left.iter().enumerate().rev() {
        for (y, new) in right.iter().enumerate().rev() {
            let score = if bound(long[x], wide[y]) > PAIRING_THRESHOLD { similarity(old, new) } else { 0. };
            scores[x][y] = if score > PAIRING_THRESHOLD { score } else { 0. };
            let together = best[x + 1][y + 1] + scores[x][y];
            best[x][y] = together.max(best[x + 1][y]).max(best[x][y + 1]);
        }
    }
    let (mut x, mut y) = (0, 0);
    let mut found = Vec::new();
    while x < a && y < b {
        let score = scores[x][y];
        if score > 0. && best[x][y] == best[x + 1][y + 1] + score {
            found.push(Pair::Both(hunk.old.start + x, hunk.new.start + y));
            (x, y) = (x + 1, y + 1);
        } else if best[x][y] == best[x + 1][y] {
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

/// 長さが `a` と `b` の行の、似ている度合いの上限。共通する文字は、短い方の長さを超えない。
fn bound(a: usize, b: usize) -> f32 {
    if a + b == 0 { 1. } else { 2. * a.min(b) as f32 / (a + b) as f32 }
}

/// 組を探す手間の見積もり。長さで除ける組は数えない。
fn cost(old: &[usize], new: &[usize]) -> usize {
    let cells = old.iter().flat_map(|a| new.iter().map(move |b| (*a, *b)));
    let costs =
        cells.filter(|(a, b)| bound(*a, *b) > PAIRING_THRESHOLD).map(|(a, b)| (a + b).saturating_pow(2));
    costs.fold(0, usize::saturating_add)
}
