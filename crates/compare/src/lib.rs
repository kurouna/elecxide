//! 2 つの本文を比べ、左右に並べるための対応を求める。
//!
//! 行は `\n` で分ける。終わりの改行の後ろにも空の行がある。空の本文は、比べるときは 0 行、見せるときは 1 行。

mod characters;
mod copy;
mod hunks;
mod pairs;

use std::ops::Range;

use text::Text;

pub use characters::characters;
pub use copy::replacement;
pub use hunks::{Hunk, Options, hunks, hunks_until, key, lines};
pub use pairs::{Pair, pairs};

/// 行の変わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Added,
    Removed,
    Changed,
}

/// 片側に付ける印。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Side {
    /// 変わった行。同じ変わり方で続くものは 1 つにまとめる。
    pub rows: Vec<(Range<usize>, Kind)>,
    /// 相手にだけある行の数だけ、この行の前を空ける。行の数と同じ番号なら、いちばん後ろ。
    pub gaps: Vec<(usize, usize)>,
    /// 変わった行の中の、違う文字。本文の中のバイト位置。
    pub words: Vec<Range<usize>>,
}

impl Side {
    fn row(&mut self, line: usize, kind: Kind) {
        match self.rows.last_mut() {
            Some((lines, last)) if *last == kind && lines.end == line => lines.end += 1,
            _ => self.rows.push((line..line + 1, kind)),
        }
    }

    /// 空の本文にも、見せる行は 1 つある。その行が、相手の 1 行目と並ぶ。
    fn fill_empty(&mut self) {
        let missing = self.gaps.iter().map(|(_, count)| count).sum::<usize>();
        self.gaps = if missing > 1 { vec![(1, missing - 1)] } else { Vec::new() };
    }

    fn gap(&mut self, line: usize) {
        match self.gaps.last_mut() {
            Some((last, count)) if *last == line => *count += 1,
            _ => self.gaps.push((line, 1)),
        }
    }
}

/// 比べた結果。`sides` は元の本文と、新しい本文の順。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    pub hunks: Vec<Hunk>,
    pub sides: [Side; 2],
}

impl Comparison {
    /// `stop` が真を返したら、途中でやめて `None` を返す。
    pub fn new(old: &Text, new: &Text, options: Options, stop: &dyn Fn() -> bool) -> Option<Self> {
        let texts = [old.slice(0..old.len()), new.slice(0..new.len())];
        let [a, b] = [lines(&texts[0]), lines(&texts[1])];
        if stop() {
            return None;
        }
        let starts = [starts(&a), starts(&b)];
        let mut found = Self { hunks: hunks_until(&a, &b, options, stop)?, ..Self::default() };
        for hunk in &found.hunks {
            let [left, right] = &mut found.sides;
            // 次に見せる行。相手だけの行があれば、その前を空ける
            let (mut i, mut j) = (hunk.old.start, hunk.new.start);
            for pair in pairs(&a, &b, hunk) {
                if stop() {
                    return None;
                }
                match pair {
                    Pair::Both(x, y) => {
                        left.row(x, Kind::Changed);
                        right.row(y, Kind::Changed);
                        let [old, new] = characters(a[x], b[y]).unwrap_or_default();
                        let shift = |start: usize| move |r: Range<usize>| start + r.start..start + r.end;
                        left.words.extend(old.into_iter().map(shift(starts[0][x])));
                        right.words.extend(new.into_iter().map(shift(starts[1][y])));
                        (i, j) = (x + 1, y + 1);
                    }
                    Pair::Old(x) => {
                        left.row(x, Kind::Removed);
                        right.gap(j);
                        i = x + 1;
                    }
                    Pair::New(y) => {
                        right.row(y, Kind::Added);
                        left.gap(i);
                        j = y + 1;
                    }
                }
            }
        }
        for (side, lines) in found.sides.iter_mut().zip([&a, &b]) {
            if lines.is_empty() {
                side.fill_empty();
            }
        }
        Some(found)
    }
}

/// 行の頭のバイト位置。
fn starts(lines: &[&str]) -> Vec<usize> {
    let next = |at: &mut usize, line: &&str| Some(std::mem::replace(at, *at + line.len() + 1));
    lines.iter().scan(0, next).collect()
}
