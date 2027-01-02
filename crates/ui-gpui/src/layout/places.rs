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
    pub fn new(text: &str, width: f32, glyphs: impl IntoIterator<Item = (usize, f32)>) -> Self {
        let len = text.len();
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
            let letter = text.get(cells[i].start..).and_then(|rest| rest.chars().next());
            cells[i].is_leftward = match letter {
                Some(c) if is_right_to_left(c) => true,
                Some(c) if c.is_alphanumeric() => false,
                // 空白や記号の向きは、並びから分かる
                _ => next || previous,
            };
        }
        Self { cells, len, width }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    /// 文字の前にカーソルを置く横位置。1 つの箱の途中なら、箱を文字の長さで分ける。終わりなら、最後の文字の書き終わる側。
    pub fn x_at(&self, at: usize) -> f32 {
        let Some(cell) = self.cells.iter().find(|c| (c.start..c.end).contains(&at) && at < self.len) else {
            let last = self.cells.iter().max_by_key(|c| c.end).filter(|_| at > 0);
            return last.map_or(0., Cell::far);
        };
        cell.x_at(at)
    }

    /// `range` の文字の、左端と右端。画面で離れていれば、間も含む。
    pub fn span(&self, range: &Range<usize>) -> (f32, f32) {
        let spans = self.spans(range);
        let ends = spans.first().zip(spans.last()).map(|((left, _), (_, right))| (*left, *right));
        ends.unwrap_or_else(|| (self.x_at(range.start), self.x_at(range.start)))
    }

    /// 横位置にある箱の始まり。段の右端より右なら `None`。
    pub fn at_x(&self, x: f32) -> Option<usize> {
        self.cells.iter().find(|c| x < c.right).map(|c| c.start)
    }

    /// `range` の文字のある所。画面で離れていれば、いくつかに分かれる。左から並べる。
    pub fn spans(&self, range: &Range<usize>) -> Vec<(f32, f32)> {
        self.all_spans(std::slice::from_ref(range)).into_iter().map(|(_, span)| span).collect()
    }

    /// いくつもの範囲の `spans` を、範囲の番号を付けて 1 度に求める。範囲は重ならず、始まりの順。
    pub fn all_spans(&self, ranges: &[Range<usize>]) -> Vec<(usize, (f32, f32))> {
        let mut spans: Vec<(usize, (f32, f32))> = Vec::new();
        for cell in &self.cells {
            let first = ranges.partition_point(|range| range.end <= cell.start);
            let within = ranges.iter().enumerate().skip(first).take_while(|(_, r)| r.start < cell.end);
            for (n, range) in within.filter(|(_, r)| r.start < r.end) {
                let ends = [range.start.max(cell.start), range.end.min(cell.end)];
                let [a, b] = ends.map(|at| if at == cell.end { cell.far() } else { cell.x_at(at) });
                let (left, right) = (a.min(b), a.max(b));
                match spans.last_mut() {
                    Some((last, (_, end))) if *last == n && *end == left => *end = right,
                    _ => spans.push((n, (left, right))),
                }
            }
        }
        spans
    }
}

impl Cell {
    /// 中の文字の、書き始める側の端。
    fn x_at(&self, at: usize) -> f32 {
        let part = (at - self.start) as f32 / (self.end - self.start) as f32 * (self.right - self.left);
        if self.is_leftward { self.right - part } else { self.left + part }
    }

    /// 書き終わる側の端。
    fn far(&self) -> f32 {
        if self.is_leftward { self.left } else { self.right }
    }
}

/// ヘブライ文字やアラビア文字など、右から左へ書く文字。
fn is_right_to_left(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
        || matches!(c, '\u{10800}'..='\u{10FFF}' | '\u{1E800}'..='\u{1EFFF}')
}
