use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use constants::display::{MAX_ROW_BYTES, MIN_WRAP_COLUMNS, WRAP_SEGMENT_BYTES};
use text::{Text, Wrap, wrap_breaks};

use crate::host::TextMeasure;
use crate::model::view::Anchor;

/// 本文を出す場所。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Screen {
    /// 見える段の数 (端数あり)。
    pub rows: f32,
    /// 余白を除いた幅。
    pub width: f32,
    pub wrap: Option<Wrap>,
    pub tab_width: usize,
}

/// 画面の 1 段になる本文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VisualRow {
    pub line: usize,
    /// 改行を含まない。
    pub range: Range<usize>,
    line_range: Range<usize>,
}

impl VisualRow {
    pub fn is_first(&self) -> bool {
        self.range.start == self.line_range.start
    }

    /// 同じ行が次の段へ続く。
    pub fn wraps(&self) -> bool {
        self.range.end < self.line_range.end
    }

    /// 行の先頭からのバイト数。
    pub fn offset(&self) -> usize {
        self.range.start - self.line_range.start
    }

    /// 行の終わりの改行も数えた大きさ。空の行も 0 にならない。
    fn weight(&self) -> f64 {
        (self.range.len() + usize::from(!self.wraps())) as f64
    }
}

/// 折り直す単位と、その中の段の始まり。
#[derive(Clone, Debug)]
struct Segment {
    range: Range<usize>,
    starts: Rc<[usize]>,
}

/// 本文を段の並びとして見る。呼び出しの間だけ使い、本文が変わったら作り直す。
///
/// 長い行は `WRAP_SEGMENT_BYTES` ごとの区切りで折り直すので、1 行がどれだけ長くても手間は変わらない。
/// 代わりに、区切りの所では段が短くなる。
pub(crate) struct Rows<'a> {
    pub text: &'a Text,
    pub measure: &'a dyn TextMeasure,
    pub screen: Screen,
    /// 折り返す幅。折り返さないなら `None`。
    wrap: Option<(Wrap, f32)>,
    last: RefCell<Option<Segment>>,
}

impl<'a> Rows<'a> {
    pub fn new(text: &'a Text, screen: Screen, measure: &'a dyn TextMeasure) -> Self {
        let cell = measure.advance(" ");
        // 行末のカーソルを置く 1 桁を残す。狭すぎるペインでは、折り返しても読めないので切る
        let width = screen.width - cell;
        let wrap = screen.wrap.filter(|_| width >= cell * MIN_WRAP_COLUMNS).map(|wrap| (wrap, width));
        Self { text, measure, screen, wrap, last: RefCell::new(None) }
    }

    pub fn is_wrapping(&self) -> bool {
        self.wrap.is_some()
    }

    /// 本文を折ったときの、2 段目以後の始まり。
    pub fn breaks(&self, s: &str) -> Vec<usize> {
        let Some((wrap, width)) = self.wrap else { return Vec::new() };
        wrap_breaks(s, width, wrap, self.screen.tab_width, &|g| self.measure.advance(g))
    }

    /// 折り直す単位のうち、`at` を含むもの。行の終わりは最後の単位に入る。
    fn segment(&self, line: &Range<usize>, at: usize) -> Segment {
        if let Some(last) = &*self.last.borrow()
            && (last.range.contains(&at) || (at == line.end && last.range.end == at && !line.is_empty()))
        {
            return last.clone();
        }
        let index = (at - line.start).min(line.len().saturating_sub(1)) / WRAP_SEGMENT_BYTES;
        let edge = |i: usize| self.text.ceil(line.start + i * WRAP_SEGMENT_BYTES).min(line.end);
        let range = edge(index)..edge(index + 1);
        let breaks = self.breaks(&self.text.slice(range.clone()));
        let starts = [0].into_iter().chain(breaks).map(|b| range.start + b).collect();
        let segment = Segment { range, starts };
        *self.last.borrow_mut() = Some(segment.clone());
        segment
    }

    /// `at` のある段。折り返した所は次の段の始まり。
    pub fn row_at(&self, at: usize) -> VisualRow {
        let line = self.text.line_of(at);
        let line_range = self.text.line_range(line);
        if !self.is_wrapping() {
            return VisualRow { line, range: line_range.clone(), line_range };
        }
        let segment = self.segment(&line_range, at);
        let next = segment.starts.partition_point(|s| *s <= at);
        let end = segment.starts.get(next).copied().unwrap_or(segment.range.end);
        VisualRow { line, range: segment.starts[next - 1]..end, line_range }
    }

    /// 段と同じ単位で折り直す範囲の終わり。
    pub fn segment_end(&self, row: &VisualRow) -> usize {
        if self.is_wrapping() {
            self.segment(&row.line_range, row.range.start).range.end
        } else {
            row.range.end
        }
    }

    pub fn last(&self) -> VisualRow {
        self.row_at(self.text.len())
    }

    pub fn next(&self, row: &VisualRow) -> Option<VisualRow> {
        if row.wraps() {
            Some(self.row_at(row.range.end))
        } else {
            (row.line + 1 < self.text.line_count()).then(|| self.row_at(self.text.line_start(row.line + 1)))
        }
    }

    fn previous(&self, row: &VisualRow) -> Option<VisualRow> {
        if !row.is_first() {
            Some(self.row_at(self.text.floor(row.range.start - 1)))
        } else {
            row.line.checked_sub(1).map(|line| self.row_at(self.text.line_range(line).end))
        }
    }

    /// `n` 段だけ動く (負なら上へ)。返すのは、端で止まるまでに動けた数。
    pub fn walk(&self, from: &VisualRow, n: i64) -> (VisualRow, i64) {
        if !self.is_wrapping() {
            let line = from.line.saturating_add_signed(n as isize).min(self.text.line_count() - 1);
            return (self.row_at(self.text.line_start(line)), line as i64 - from.line as i64);
        }
        let mut row = from.clone();
        for moved in 0..n.abs() {
            match if n > 0 { self.next(&row) } else { self.previous(&row) } {
                Some(next) => row = next,
                None => return (row, moved * n.signum()),
            }
        }
        (row, n)
    }

    /// `from` から `to` まで下る段の数。`limit` を超えるか、`to` が上にあれば `None`。
    pub fn distance(&self, from: &VisualRow, to: &VisualRow, limit: usize) -> Option<usize> {
        if !self.is_wrapping() {
            return to.line.checked_sub(from.line).filter(|n| *n <= limit);
        }
        let mut row = from.clone();
        for n in 0..=limit {
            if row.range.start >= to.range.start {
                return (row.range == to.range).then_some(n);
            }
            row = self.next(&row)?;
        }
        None
    }

    /// 1 段に出す範囲。折り返さない長い行は、`cursor` のある付近だけにする。
    pub fn shown(&self, row: &VisualRow, cursor: Option<usize>) -> Range<usize> {
        let range = row.range.clone();
        if range.len() <= MAX_ROW_BYTES {
            return range;
        }
        // 始まりを半分の単位でそろえ、カーソルが 1 文字動くたびに段の中身が変わらないようにする
        let step = MAX_ROW_BYTES / 2;
        let col = cursor.filter(|c| range.contains(c) || *c == range.end).map_or(0, |c| c - range.start);
        let start = self.text.floor(range.start + (col / step).saturating_sub(1) * step);
        start..self.text.floor((start + MAX_ROW_BYTES).min(range.end))
    }

    /// 段の左端から `x` にある文字。次の段へ続くなら、段の右は最後の文字の前になる。
    pub fn byte_at(&self, row: &VisualRow, cursor: Option<usize>, x: f32) -> usize {
        let shown = self.shown(row, cursor);
        let at = shown.start + self.measure.byte_at(&self.text.slice(shown.clone()), x);
        if row.wraps() && at >= row.range.end { self.end_of(row) } else { at }
    }

    /// カーソルを置ける、段のいちばん右。
    pub fn end_of(&self, row: &VisualRow) -> usize {
        if row.wraps() {
            self.text.prev_grapheme(row.range.end).unwrap_or(0).max(row.range.start)
        } else {
            row.range.end
        }
    }

    // --- 画面の上端 ---

    pub fn anchor(row: &VisualRow) -> Anchor {
        Anchor { at: row.range.start, hidden: 0. }
    }

    /// 上端を段の数だけ動かす。先頭と、最後の段より先へは行かない。
    pub fn step(&self, top: Anchor, delta: f64) -> Anchor {
        let to = top.hidden + delta;
        let n = to.floor();
        let (row, moved) = self.walk(&self.row_at(top.at), n as i64);
        let hidden = if moved == n as i64 { to - n } else { 0. };
        Anchor { at: row.range.start, hidden }
    }

    /// 最後の段の下に `space` 段分の空きを残して末尾を出す上端。1 画面に収まるなら先頭。
    pub fn bottom(&self, space: f64) -> Anchor {
        let rows = f64::from(self.screen.rows);
        let last = self.last();
        let (_, above) = self.walk(&last, -(rows.floor() as i64));
        if -above < rows.floor() as i64 {
            return Anchor::default();
        }
        self.step(Self::anchor(&last), 1. + space - rows)
    }

    /// 全体のどこか。行の番号に、行の中の割合を足した数。段を数えないので、どこでも同じ手間で求まる。
    pub fn position(&self, top: Anchor) -> f64 {
        let row = self.row_at(top.at);
        let within = row.offset() as f64 + top.hidden * row.weight();
        row.line as f64 + within / (row.line_range.len() + 1) as f64
    }

    pub fn at_position(&self, position: f64) -> Anchor {
        let line = (position.max(0.) as usize).min(self.text.line_count() - 1);
        let range = self.text.line_range(line);
        let within = position.max(0.).fract() * (range.len() + 1) as f64;
        let row = self.row_at(self.text.floor(range.start + within as usize).min(range.end));
        let hidden = ((within - row.offset() as f64) / row.weight()).clamp(0., 1.);
        Anchor { at: row.range.start, hidden: if hidden < 1. { hidden } else { 0. } }
    }
}
