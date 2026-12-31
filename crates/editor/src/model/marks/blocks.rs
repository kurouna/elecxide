//! 行の前や後ろに足した段と、段の番号の対応。

use std::ops::Range;
use std::rc::Rc;

use style::Face;

/// 行の中での段の位置。書いた順が、上から下の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Part {
    /// 行の前に足した段の番号。
    Above(usize),
    /// 本文の段が始まる、つないだ行の中の位置。
    Text(usize),
    /// 行の後ろに足した段の番号。
    Below(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RowKey {
    pub line: usize,
    pub part: Part,
}

/// 行のどちら側に足すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Above,
    Below,
}

/// 足した段の中身。折り返さず、カーソルも入らない。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockRow {
    pub text: String,
    pub spans: Vec<(Range<usize>, Face)>,
    /// 段の端から端までの色。
    pub tint: Option<Face>,
}

/// 1 行の片側に足した段のまとまり。
#[derive(Clone, Debug)]
struct Block {
    line: usize,
    side: Side,
    rows: Vec<Rc<[BlockRow]>>,
    len: usize,
    /// これより前に足した段の数。
    before: usize,
}

impl Block {
    /// 折り返さないとしたときの、最初の段の番号。
    fn first(&self) -> usize {
        self.line + self.before + usize::from(self.side == Side::Below)
    }

    fn row(&self, n: usize) -> RowKey {
        let part = if self.side == Side::Above { Part::Above(n) } else { Part::Below(n) };
        RowKey { line: self.line, part }
    }
}

/// 足した段のすべて。行の順に並べ、個数の累計を持つので、どの段へも 2 分探索で行ける。
#[derive(Clone, Debug, Default)]
pub(crate) struct Blocks(Vec<Block>);

impl Blocks {
    pub fn new(blocks: impl IntoIterator<Item = (usize, Side, Rc<[BlockRow]>)>) -> Self {
        let mut all: Vec<_> = blocks.into_iter().filter(|(.., rows)| !rows.is_empty()).collect();
        all.sort_by_key(|(line, side, _)| (*line, *side));
        let mut merged: Vec<Block> = Vec::new();
        for (line, side, rows) in all {
            match merged.last_mut().filter(|b| (b.line, b.side) == (line, side)) {
                Some(block) => {
                    block.len += rows.len();
                    block.rows.push(rows);
                }
                None => {
                    let before = merged.last().map_or(0, |b| b.before + b.len);
                    merged.push(Block { line, side, len: rows.len(), rows: vec![rows], before });
                }
            }
        }
        Self(merged)
    }

    /// 足した段の数。
    pub fn len(&self) -> usize {
        self.before(usize::MAX)
    }

    /// `line` より前の行に足した段の数。
    pub fn before(&self, line: usize) -> usize {
        let next = self.0.partition_point(|b| b.line < line);
        next.checked_sub(1).map_or(0, |i| self.0[i].before + self.0[i].len)
    }

    fn find(&self, line: usize, side: Side) -> Option<&Block> {
        let at = self.0.binary_search_by_key(&(line, side), |b| (b.line, b.side));
        at.ok().map(|i| &self.0[i])
    }

    pub fn count(&self, line: usize, side: Side) -> usize {
        self.find(line, side).map_or(0, |b| b.len)
    }

    pub fn row(&self, key: RowKey) -> Option<&BlockRow> {
        let (side, mut n) = match key.part {
            Part::Above(n) => (Side::Above, n),
            Part::Below(n) => (Side::Below, n),
            Part::Text(_) => return None,
        };
        for rows in &self.find(key.line, side)?.rows {
            match rows.get(n) {
                Some(row) => return Some(row),
                None => n -= rows.len(),
            }
        }
        None
    }

    /// 1 行を 1 段と数えたときの、段の番号。
    pub fn index(&self, key: RowKey) -> usize {
        let start = key.line + self.before(key.line);
        let above = || self.count(key.line, Side::Above);
        start
            + match key.part {
                Part::Above(n) => n,
                Part::Text(_) => above(),
                Part::Below(n) => above() + 1 + n,
            }
    }

    /// `index` の逆。
    pub fn key(&self, index: usize) -> RowKey {
        let next = self.0.partition_point(|b| b.first() <= index);
        let Some(block) = next.checked_sub(1).map(|i| &self.0[i]) else {
            return RowKey { line: index, part: Part::Text(0) };
        };
        let n = index - block.first();
        if n < block.len {
            return block.row(n);
        }
        RowKey { line: index - block.before - block.len, part: Part::Text(0) }
    }
}
