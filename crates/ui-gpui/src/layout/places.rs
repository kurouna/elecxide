//! 組んだ 1 段の、文字の位置と画面の横位置との対応。
//!
//! 右から左へ書く文字では、本文の順と画面の順が違う。1 文字ずつの箱にして、箱の中で行き来する。

use std::ops::Range;

/// 1 つにまとめて描かれる文字。合字や、結合した絵文字は 1 つになる。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cell {
    start: usize,
    end: usize,
    left: f32,
    right: f32,
    /// 右から左へ書くか。
    is_leftward: bool,
}

/// 画面で左から並べた箱。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    cells: Vec<Cell>,
    len: usize,
    width: f32,
}

impl Places {
    /// `glyphs` は、画面で左から並べた (本文の位置, 左端)。
    pub fn new(len: usize, width: f32, glyphs: impl IntoIterator<Item = (usize, f32)>) -> Self {
        let mut cells: Vec<Cell> = Vec::new();
        for (start, left) in glyphs {
            match cells.last_mut() {
                // 濁点や記号を重ねたもの
                Some(last) if last.start == start => {}
                last => {
                    last.into_iter().for_each(|last| last.right = left);
                    cells.push(Cell { start, end: len, left, right: width, is_leftward: false });
                }
            }
        }
        // 絵を少し内側に置く書体がある。段の始まりは、それによらない
        cells.first_mut().into_iter().for_each(|first| first.left = 0.);
        let mut order: Vec<usize> = (0..cells.len()).collect();
        order.sort_by_key(|i| cells[*i].start);
        order.windows(2).for_each(|pair| cells[pair[0]].end = cells[pair[1]].start);
        for i in 0..cells.len() {
            // 本文で隣の文字が、画面で逆の側に並ぶ
            let next = cells.get(i + 1).is_some_and(|next| next.end == cells[i].start);
            let previous = i > 0 && cells[i - 1].start == cells[i].end;
            cells[i].is_leftward = next || previous;
        }
        Self { cells, len, width }
    }

    /// 文字の前にカーソルを置く横位置。1 つの箱の途中なら、箱を文字の長さで分ける。
    pub fn x_at(&self, at: usize) -> f32 {
        let Some(cell) = self.cells.iter().find(|c| (c.start..c.end).contains(&at) && at < self.len) else {
            return if at == 0 { 0. } else { self.width };
        };
        let part = (at - cell.start) as f32 / (cell.end - cell.start) as f32 * (cell.right - cell.left);
        if cell.is_leftward { cell.right - part } else { cell.left + part }
    }

    /// 横位置にある箱の始まり。段の右端より右なら `None`。
    pub fn at_x(&self, x: f32) -> Option<usize> {
        self.cells.iter().find(|c| x < c.right).map(|c| c.start)
    }

    /// `range` の文字のある所。画面で離れていれば、いくつかに分かれる。左から並べる。
    pub fn spans(&self, range: &Range<usize>) -> Vec<(f32, f32)> {
        let mut spans: Vec<(f32, f32)> = Vec::new();
        for cell in self.cells.iter().filter(|c| c.start < range.end && range.start < c.end) {
            let ends = [range.start.max(cell.start), range.end.min(cell.end)];
            let [a, b] = ends.map(|at| if at == cell.end { cell.far() } else { self.x_at(at) });
            let (left, right) = (a.min(b), a.max(b));
            match spans.last_mut() {
                Some((_, end)) if *end == left => *end = right,
                _ => spans.push((left, right)),
            }
        }
        spans
    }
}

impl Cell {
    /// 書き終わる側の端。
    fn far(&self) -> f32 {
        if self.is_leftward { self.left } else { self.right }
    }
}
