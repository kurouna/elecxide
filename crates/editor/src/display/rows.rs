use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use constants::display::{MAX_ROW_BYTES, MIN_WRAP_COLUMNS, WRAP_SEGMENT_BYTES};
use text::{Text, Wrap, wrap_breaks};

use super::blocks::{BlockRow, Blocks, Side};
use super::line::{Inline, Line};
use crate::model::view::Anchor;
use crate::outside::host::Measure;

/// 本文を出す場所。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Screen {
    /// 上と下の余白の高さ。段の高さに対する割合。
    pub edge: f32,
    /// 余白を除いた所に見える段の数 (端数あり)。
    pub rows: f32,
    /// 本文の左の余白。
    pub gutter: f32,
    /// 余白を除いた幅。
    pub width: f32,
    pub wrap: Option<Wrap>,
    pub tab_width: usize,
}

/// 本文を段に並べる材料。作るのは `Editor` だけなので、描画もクリックも移動も同じ段を見る。
#[derive(Clone)]
pub(crate) struct Layout<'a> {
    pub measure: Measure<'a>,
    pub screen: Screen,
    /// 位置の順。
    pub inlines: Vec<Inline>,
    pub blocks: Rc<Blocks>,
}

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

/// 画面の 1 段。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VisualRow {
    pub key: RowKey,
    /// 本文の段なら、つないだ行の中の範囲。改行を含まない。足した段なら空。
    pub range: Range<usize>,
    /// つないだ行の長さ。
    len: usize,
}

impl VisualRow {
    pub fn line(&self) -> usize {
        self.key.line
    }

    /// 本文の段か。偽なら、足した段。
    pub fn is_text(&self) -> bool {
        matches!(self.key.part, Part::Text(_))
    }

    /// 行の始まる段か。
    pub fn is_first(&self) -> bool {
        self.key.part == Part::Text(0)
    }

    /// 同じ行が次の段へ続く。
    pub fn wraps(&self) -> bool {
        self.is_text() && self.range.end < self.len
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

/// 本文と差し込みを、段の並びとして見る。呼び出しの間だけ使い、本文が変わったら作り直す。
///
/// 長い行は `WRAP_SEGMENT_BYTES` ごとの区切りで折り直すので、1 行がどれだけ長くても手間は変わらない。
/// 代わりに、区切りの所では段が短くなる。
pub(crate) struct Rows<'a> {
    pub text: &'a Text,
    pub measure: Measure<'a>,
    pub screen: Screen,
    inlines: Vec<Inline>,
    blocks: Rc<Blocks>,
    /// 折り返す幅。折り返さないなら `None`。
    wrap: Option<(Wrap, f32)>,
    /// 折り直したことのある区切り。行の番号と、行の中の番号で引く。
    segments: RefCell<BTreeMap<(usize, usize), Segment>>,
    /// 折り返すとき、最後の段から上へ 1 画面分。
    tail: OnceCell<Vec<VisualRow>>,
}

impl<'a> Rows<'a> {
    pub fn new(text: &'a Text, layout: Layout<'a>) -> Self {
        let Layout { measure, screen, inlines, blocks } = layout;
        let cell = measure.advance(" ");
        // 行末のカーソルを置く 1 桁を残す。狭すぎるペインでは、折り返しても読めないので切る
        let width = screen.width - cell;
        let wrap = screen.wrap.filter(|_| width >= cell * MIN_WRAP_COLUMNS).map(|wrap| (wrap, width));
        let segments = RefCell::default();
        Self { text, measure, screen, inlines, blocks, wrap, segments, tail: OnceCell::new() }
    }

    /// `at` のある行の番号を、足した段も数えて求める。
    pub fn index_of(&self, at: usize) -> usize {
        self.blocks.index(RowKey { line: self.text.line_of(at), part: Part::Text(0) })
    }

    /// `index_of` の逆。足した段なら、それを足した行の頭。
    pub fn line_start_at(&self, index: usize) -> usize {
        let line = self.blocks.key(index.min(self.len() as usize - 1)).line;
        self.text.line_start(line)
    }

    pub fn is_wrapping(&self) -> bool {
        self.wrap.is_some()
    }

    pub fn line(&self, line: usize) -> Line<'_> {
        let range = self.text.line_range(line);
        let from = self.inlines.partition_point(|i| i.at < range.start);
        let to = self.inlines.partition_point(|i| i.at <= range.end);
        Line { text: self.text, start: range.start, end: range.end, inlines: &self.inlines[from..to] }
    }

    pub fn block(&self, row: &VisualRow) -> Option<&BlockRow> {
        self.blocks.row(row.key)
    }

    // --- 段を求める ---

    /// 折り直す単位のうち、`at` を含むもの。行の終わりは最後の単位に入る。
    fn segment(&self, number: usize, line: &Line<'_>, (wrap, width): (Wrap, f32), at: usize) -> Segment {
        let len = line.len();
        let index = at.min(len.saturating_sub(1)) / WRAP_SEGMENT_BYTES;
        if let Some(known) = self.segments.borrow().get(&(number, index)) {
            return known.clone();
        }
        let edge = |i: usize| line.ceil(i * WRAP_SEGMENT_BYTES).min(len);
        let range = edge(index)..edge(index + 1);
        let source = line.slice(range.clone());
        let breaks = wrap_breaks(&source, width, wrap, self.screen.tab_width, &|g| self.measure.advance(g));
        let starts = [0].into_iter().chain(breaks).map(|b| range.start + b).collect();
        let segment = Segment { range, starts };
        self.segments.borrow_mut().insert((number, index), segment.clone());
        segment
    }

    /// つないだ行の `at` のある段。折り返した所は次の段の始まり。
    fn text_row(&self, number: usize, at: usize) -> VisualRow {
        let line = self.line(number);
        let len = line.len();
        let range = match self.wrap {
            None => 0..len,
            Some(wrap) => {
                let segment = self.segment(number, &line, wrap, at.min(len));
                let next = segment.starts.partition_point(|s| *s <= at);
                let end = segment.starts.get(next).copied().unwrap_or(segment.range.end);
                segment.starts[next - 1]..end
            }
        };
        VisualRow { key: RowKey { line: number, part: Part::Text(range.start) }, range, len }
    }

    /// 今ある段のうち、`key` のものか、いちばん近いもの。
    fn row(&self, key: RowKey) -> VisualRow {
        let block = VisualRow { key, range: 0..0, len: 0 };
        match key.part {
            Part::Above(n) if n < self.blocks.count(key.line, Side::Above) => block,
            Part::Above(_) => self.text_row(key.line, 0),
            Part::Text(at) => self.text_row(key.line, at),
            Part::Below(n) => match self.blocks.count(key.line, Side::Below).checked_sub(1) {
                Some(last) => {
                    VisualRow { key: RowKey { line: key.line, part: Part::Below(n.min(last)) }, ..block }
                }
                None => self.text_row(key.line, usize::MAX),
            },
        }
    }

    /// 本文の位置をカーソルとして見せる段。
    pub fn row_at(&self, at: usize) -> VisualRow {
        let line = self.text.line_of(at);
        self.text_row(line, self.line(line).caret(at))
    }

    fn first(&self) -> VisualRow {
        self.row(RowKey { line: 0, part: Part::Above(0) })
    }

    pub fn last(&self) -> VisualRow {
        self.row(RowKey { line: self.text.line_count() - 1, part: Part::Below(usize::MAX) })
    }

    pub fn next(&self, row: &VisualRow) -> Option<VisualRow> {
        let line = row.key.line;
        let part = match row.key.part {
            Part::Above(n) => Part::Above(n + 1),
            Part::Text(_) if row.wraps() => Part::Text(row.range.end),
            Part::Text(_) => Part::Below(0),
            Part::Below(n) => Part::Below(n + 1),
        };
        if let Part::Below(n) = part
            && n >= self.blocks.count(line, Side::Below)
        {
            return (line + 1 < self.text.line_count())
                .then(|| self.row(RowKey { line: line + 1, part: Part::Above(0) }));
        }
        Some(self.row(RowKey { line, part }))
    }

    fn previous(&self, row: &VisualRow) -> Option<VisualRow> {
        let line = row.key.line;
        let part = match row.key.part {
            Part::Below(0) => Part::Text(usize::MAX),
            Part::Below(n) => Part::Below(n - 1),
            Part::Text(at) if at > 0 => Part::Text(self.line(line).floor(at - 1)),
            Part::Text(_) if self.blocks.count(line, Side::Above) > 0 => {
                Part::Above(self.blocks.count(line, Side::Above) - 1)
            }
            Part::Above(n) if n > 0 => Part::Above(n - 1),
            Part::Text(_) | Part::Above(_) => {
                let line = line.checked_sub(1)?;
                return Some(self.row(RowKey { line, part: Part::Below(usize::MAX) }));
            }
        };
        Some(self.row(RowKey { line, part }))
    }

    /// `n` 段だけ動く (負なら上へ)。返すのは、端で止まるまでに動けた数。
    pub fn walk(&self, from: &VisualRow, n: i64) -> (VisualRow, i64) {
        if !self.is_wrapping() {
            let from = self.blocks.index(from.key);
            let last = self.text.line_count() + self.blocks.len() - 1;
            let to = from.saturating_add_signed(n as isize).min(last);
            return (self.row(self.blocks.key(to)), to as i64 - from as i64);
        }
        self.follow(from, n, |_| true)
    }

    /// `n` 段だけ動く。足した段は飛ばして数えない。
    pub fn walk_text(&self, from: &VisualRow, n: i64) -> (VisualRow, i64) {
        if !self.is_wrapping() {
            let line = from.line().saturating_add_signed(n as isize).min(self.text.line_count() - 1);
            return (self.text_row(line, 0), line as i64 - from.line() as i64);
        }
        self.follow(from, n, VisualRow::is_text)
    }

    fn follow(&self, from: &VisualRow, n: i64, counts: fn(&VisualRow) -> bool) -> (VisualRow, i64) {
        let mut at = from.clone();
        let mut row = from.clone();
        let mut moved = 0;
        while moved < n.abs() {
            match if n > 0 { self.next(&at) } else { self.previous(&at) } {
                Some(next) => at = next,
                None => break,
            }
            if counts(&at) {
                row = at.clone();
                moved += 1;
            }
        }
        (row, moved * n.signum())
    }

    /// `from` から `to` まで下る段の数。`limit` を超えるか、`to` が上にあれば `None`。
    pub fn distance(&self, from: &VisualRow, to: &VisualRow, limit: usize) -> Option<usize> {
        if !self.is_wrapping() {
            let distance = self.blocks.index(to.key).checked_sub(self.blocks.index(from.key));
            return distance.filter(|n| *n <= limit);
        }
        let mut row = from.clone();
        for n in 0..=limit {
            if row.key >= to.key {
                return (row.key == to.key).then_some(n);
            }
            row = self.next(&row)?;
        }
        None
    }

    /// カーソルの段より下に、打っている途中の文字が続く段の数。
    pub fn tail(&self, cursor: usize) -> usize {
        let number = self.text.line_of(cursor);
        let line = self.line(number);
        let Some(inline) = line.inlines.iter().find(|i| i.at == cursor && i.caret.is_some()) else {
            return 0;
        };
        let end = line.floor(line.before(cursor) + inline.text.len() - 1);
        let last = self.text_row(number, end);
        self.distance(&self.row_at(cursor), &last, self.screen.rows as usize).unwrap_or(0)
    }

    // --- 段と本文の位置 ---

    /// 足した段なら、隣の本文の段。
    fn beside(&self, row: &VisualRow) -> VisualRow {
        match row.key.part {
            Part::Above(_) => self.text_row(row.key.line, 0),
            Part::Text(_) => row.clone(),
            Part::Below(_) => self.text_row(row.key.line, usize::MAX),
        }
    }

    /// 段の始まりにある本文の位置。
    pub fn start_of(&self, row: &VisualRow) -> usize {
        self.line(row.line()).to_text(self.beside(row).range.start)
    }

    /// カーソルを置ける、段のいちばん右。
    pub fn end_of(&self, row: &VisualRow) -> usize {
        let row = self.beside(row);
        let line = self.line(row.line());
        if !row.wraps() {
            return line.end;
        }
        let shown = Text::from(&*line.slice(row.range.clone()));
        line.to_text(row.range.start + shown.prev_grapheme(shown.len()).unwrap_or(0))
    }

    /// 次の段が始まる本文の位置。
    pub fn next_start(&self, row: &VisualRow) -> usize {
        self.line(row.line()).to_text(row.range.end)
    }

    /// 1 段に出す、つないだ行の中の範囲。折り返さない長い行は、`cursor` のある付近だけにする。
    pub fn shown(&self, row: &VisualRow, cursor: usize) -> Range<usize> {
        let range = row.range.clone();
        if range.len() <= MAX_ROW_BYTES {
            return range;
        }
        // 始まりを半分の単位でそろえ、カーソルが 1 文字動くたびに段の中身が変わらないようにする
        let step = MAX_ROW_BYTES / 2;
        let line = self.line(row.line());
        let caret = (line.start..=line.end).contains(&cursor).then(|| line.caret(cursor));
        let col = caret.filter(|c| (range.start..=range.end).contains(c)).map_or(0, |c| c - range.start);
        let from = range.start + (col / step).saturating_sub(1) * step;
        // どちらの端も文字の途中なら外へ広げる。縮めると、端にいるカーソルが外に出る
        line.floor(from)..line.ceil((from + MAX_ROW_BYTES).min(range.end))
    }

    /// 段に出す本文の範囲。
    pub fn shown_text(&self, row: &VisualRow, cursor: usize) -> Range<usize> {
        let row = self.beside(row);
        let (line, shown) = (self.line(row.line()), self.shown(&row, cursor));
        line.to_text(shown.start)..line.to_text(shown.end)
    }

    /// 段に出す文字。
    pub fn slice(&self, row: &VisualRow, shown: Range<usize>) -> Cow<'_, str> {
        let line = self.line(row.line());
        Cow::Owned(line.slice(shown).into_owned())
    }

    /// カーソルの、段に出す文字の中の位置。
    pub fn caret_in(&self, row: &VisualRow, shown: &Range<usize>, cursor: usize) -> usize {
        self.line(row.line()).caret(cursor) - shown.start
    }

    /// 段の左端から `x` にある本文の位置。次の段へ続くなら、段の右は最後の文字の前になる。
    pub fn byte_at(&self, row: &VisualRow, cursor: usize, x: f32) -> usize {
        let row = self.beside(row);
        let shown = self.shown(&row, cursor);
        let at = shown.start + self.measure.byte_at(&self.slice(&row, shown.clone()), x);
        if row.wraps() && at >= row.range.end { self.end_of(&row) } else { self.line(row.line()).to_text(at) }
    }

    // --- 画面の上端 ---

    /// `row` を上端に置く。
    pub fn anchor(&self, row: &VisualRow) -> Anchor {
        let line = self.line(row.line());
        let (at, part) = match row.key.part {
            Part::Text(start) => {
                let at = line.to_text(start);
                (at, Part::Text(start - line.before(at)))
            }
            part => (line.start, part),
        };
        Anchor { at, part, hidden: 0. }
    }

    /// 上端にある段。本文や差し込みが変わっていれば、いちばん近い段。
    pub fn top(&self, top: &Anchor) -> VisualRow {
        let number = self.text.line_of(top.at);
        let line = self.line(number);
        let part = match top.part {
            Part::Text(within) => Part::Text(line.before(top.at) + within.min(line.inserted(top.at))),
            part => part,
        };
        self.row(RowKey { line: number, part })
    }

    /// `a` が `b` より下にある。
    pub fn is_below(&self, a: &Anchor, b: &Anchor) -> bool {
        (self.top(a).key, a.hidden) > (self.top(b).key, b.hidden)
    }

    /// 上端を段の数だけ動かす。先頭と、最後の段より先へは行かない。
    pub fn step(&self, top: &Anchor, delta: f64) -> Anchor {
        let to = top.hidden + delta;
        let n = to.floor();
        let (row, moved) = self.walk(&self.top(top), n as i64);
        let hidden = if moved == n as i64 { to - n } else { 0. };
        Anchor { hidden, ..self.anchor(&row) }
    }

    /// 最後の段の下に `space` 段分の空きを残して末尾を出す上端。1 画面に収まるなら先頭。
    pub fn bottom(&self, space: f64) -> Anchor {
        let rows = f64::from(self.screen.rows);
        if self.above_last(rows as usize).is_none() {
            return self.anchor(&self.first());
        }
        let up = (rows - 1. - space).max(0.);
        let row = self.above_last(up.ceil() as usize).unwrap_or_else(|| self.last());
        Anchor { hidden: up.ceil() - up, ..self.anchor(&row) }
    }

    /// 最後の段から `n` 段上。無ければ `None`。`n` は 1 画面分まで。
    fn above_last(&self, n: usize) -> Option<VisualRow> {
        if !self.is_wrapping() {
            let (row, moved) = self.walk(&self.last(), -(n as i64));
            return (moved == -(n as i64)).then_some(row);
        }
        let tail = self.tail.get_or_init(|| {
            let above = |row: &VisualRow| self.previous(row);
            std::iter::successors(Some(self.last()), above).take(self.screen.rows as usize + 1).collect()
        });
        tail.get(n).cloned()
    }

    /// 全体の大きさ。`position` の上限。
    pub fn len(&self) -> f64 {
        (self.text.line_count() + self.blocks.len()) as f64
    }

    /// 全体のどこか。行を 1、足した段も 1 と数え、行の中は割合で足す。折り返した段を数えないので、
    /// どこでも同じ手間で求まる。
    pub fn position(&self, top: &Anchor) -> f64 {
        let row = self.top(top);
        let within = match row.key.part {
            Part::Text(start) => (start as f64 + top.hidden * row.weight()) / (row.len + 1) as f64,
            _ => top.hidden,
        };
        self.blocks.index(row.key) as f64 + within
    }

    /// `position` の逆。
    pub fn at_position(&self, position: f64) -> Anchor {
        let position = position.clamp(0., self.len());
        let index = (position as usize).min(self.len() as usize - 1);
        let within = (position - index as f64).min(1.);
        let key = self.blocks.key(index);
        let whole = |hidden: f64| if hidden < 1. { hidden } else { 0. };
        if !matches!(key.part, Part::Text(_)) {
            return Anchor { hidden: whole(within), ..self.anchor(&self.row(key)) };
        }
        let line = self.line(key.line);
        let within = within * (line.len() + 1) as f64;
        let row = self.text_row(key.line, line.floor(within as usize));
        let hidden = ((within - row.range.start as f64) / row.weight()).clamp(0., 1.);
        Anchor { hidden: whole(hidden), ..self.anchor(&row) }
    }
}
