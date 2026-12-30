//! 本文と、間に差し込んだものを、画面の段に並べる。

mod top;
mod walk;

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use constants::display::{MAX_ROW_BYTES, MIN_FORM_COLUMNS, MIN_WRAP_COLUMNS, WRAP_SEGMENT_BYTES};
use document::{Align, Form};
use text::{Text, Wrap, wrap_breaks};

use super::arrange::{Arrangement, Cell};
use super::blocks::{BlockRow, Blocks, Side};
use super::form::{FittedForm, FittedPicture, Stroke};
use super::line::{Inline, Line};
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
    /// 書式のある文書の見せ方。
    pub form: Option<Rc<Form>>,
    /// 行の順。
    pub pictures: Vec<FittedPicture>,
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
    /// 本文の段なら、つないだ行の中の範囲。改行を含まない。足した段なら空。表の段なら、最初の欄の分。
    pub range: Range<usize>,
    /// 同じ行の次の段の始まり。
    next: Option<usize>,
    /// つないだ行の長さ。
    len: usize,
    /// 表の行の何段目かと、行の段の数。
    turn: Option<(usize, usize)>,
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
        self.next.is_some()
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

/// 表の 1 つの欄。段の始まりと、文字の終わり。位置はつないだ行の中。
#[derive(Clone, Debug)]
struct Fold {
    starts: Vec<usize>,
    end: usize,
}

/// 段に出す、つないだ行の中の範囲。表の段では、欄ごとに離れる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shown(Vec<Range<usize>>);

impl Shown {
    pub fn ranges(&self) -> impl Iterator<Item = Range<usize>> {
        self.0.iter().cloned()
    }

    pub fn start(&self) -> usize {
        self.0.first().map_or(0, |r| r.start)
    }

    fn end(&self) -> usize {
        self.0.last().map_or(0, |r| r.end)
    }

    /// 段に出す文字の中での、範囲ごとの始まり。
    fn offsets(&self) -> impl Iterator<Item = (usize, &Range<usize>)> {
        self.0.iter().scan(0, |total, range| {
            let start = *total;
            *total += range.len();
            Some((start, range))
        })
    }

    /// つないだ行の中の位置を、段に出す文字の中の位置にする。
    fn offset(&self, joined: usize) -> usize {
        let found = self.offsets().take_while(|(_, range)| range.start <= joined).last();
        found.map_or(0, |(start, range)| start + joined - range.start)
    }

    /// 段に出す文字の `start` から始まる範囲。
    fn at(&self, start: usize) -> (usize, &Range<usize>) {
        const NONE: &Range<usize> = &(0..0);
        self.offsets().take_while(|(from, _)| *from <= start).last().unwrap_or((0, NONE))
    }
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
    form: Option<FittedForm>,
    pub pictures: Vec<FittedPicture>,
    /// 折り直したことのある区切り。行の番号と、行の中の番号で引く。
    segments: RefCell<BTreeMap<(usize, usize), Segment>>,
    /// 欄に分けたことのある表の行。
    folds: RefCell<BTreeMap<usize, Rc<[Fold]>>>,
    /// 折り返すとき、最後の段から上へ 1 画面分。
    tail: OnceCell<Vec<VisualRow>>,
}

impl<'a> Rows<'a> {
    pub fn new(text: &'a Text, layout: Layout<'a>) -> Self {
        let Layout { measure, screen, inlines, blocks, form, pictures } = layout;
        let cell = measure.advance(" ");
        // 行末のカーソルを置く 1 桁を残す。狭すぎるペインでは、折り返しても読めないので切る
        let width = screen.width - cell;
        let least = if form.is_some() { MIN_FORM_COLUMNS } else { MIN_WRAP_COLUMNS };
        let wrap = screen.wrap.filter(|_| width >= cell * least).map(|wrap| (wrap, width));
        let form = form.map(|form| FittedForm::new(form, measure.advance("0"), width));
        let (segments, folds) = Default::default();
        Self {
            text,
            measure,
            screen,
            inlines,
            blocks,
            wrap,
            form,
            pictures,
            segments,
            folds,
            tail: OnceCell::new(),
        }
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

    /// 足した段が、同じ行に足した段の中の何番目か。
    pub fn nth_block(&self, row: &VisualRow) -> usize {
        match row.key.part {
            Part::Above(n) => n,
            Part::Below(n) => self.blocks.count(row.line(), Side::Above) + n,
            Part::Text(_) => 0,
        }
    }

    // --- 段を求める ---

    /// 折り直す単位のうち、`at` を含むもの。行の終わりは最後の単位に入る。
    fn segment(&self, number: usize, line: &Line<'_>, whole: (Wrap, f32), at: usize) -> Segment {
        let len = line.len();
        let index = at.min(len.saturating_sub(1)) / WRAP_SEGMENT_BYTES;
        if let Some(known) = self.segments.borrow().get(&(number, index)) {
            return known.clone();
        }
        let edge = |i: usize| line.ceil(i * WRAP_SEGMENT_BYTES).min(len);
        let range = edge(index)..edge(index + 1);
        let look = self.form.as_ref().map(|form| (form, form.look(number)));
        let (wrap, width) = look.map_or(whole, |(form, look)| form.wrap(look));
        // 印は、折り返す幅の外に置く
        let first = if index == 0 { self.mark(number, line) } else { range.start };
        let breaks = self.breaks(&line.slice(first..range.end), (wrap, width));
        let starts = [range.start].into_iter().chain(breaks.into_iter().map(|b| first + b)).collect();
        let segment = Segment { range, starts };
        self.segments.borrow_mut().insert((number, index), segment.clone());
        segment
    }

    fn breaks(&self, source: &str, (wrap, width): (Wrap, f32)) -> Vec<usize> {
        wrap_breaks(source, width, wrap, self.screen.tab_width, &|g| self.measure.advance(g))
    }

    /// 行の頭の、項目の印の長さ。
    fn mark(&self, number: usize, line: &Line<'_>) -> usize {
        self.form.as_ref().map_or(0, |form| line.floor(form.look(number).mark))
    }

    /// 表の行なら、欄ごとの折り返し。長すぎる行は、ふつうの行として見せる。
    fn folds(&self, number: usize, line: &Line<'_>) -> Option<Rc<[Fold]>> {
        let form = self.form.as_ref()?;
        let columns = form.columns(form.look(number)).filter(|_| line.len() <= WRAP_SEGMENT_BYTES)?;
        if let Some(known) = self.folds.borrow().get(&number) {
            return Some(known.clone());
        }
        let source = line.slice(0..line.len());
        let mut start = 0;
        let folds = source.split('\t').enumerate().map(|(n, cell)| {
            let from = start;
            start += cell.len() + 1;
            let width = columns.get(n).filter(|c| c.is_narrowed && self.wrap.is_some()).map(|c| c.width);
            let breaks = width.map(|width| self.breaks(cell, (Wrap::Word, width))).unwrap_or_default();
            let starts = [from].into_iter().chain(breaks.into_iter().map(|b| from + b)).collect();
            Fold { starts, end: from + cell.len() }
        });
        let folds: Rc<[Fold]> = folds.collect();
        self.folds.borrow_mut().insert(number, folds.clone());
        Some(folds)
    }

    /// 表の行の `turn` 段目の、欄の番号と範囲。欄の終わりの段は、区切りも含む。
    fn cells(folds: &[Fold], turn: usize, len: usize) -> impl Iterator<Item = (usize, Range<usize>)> {
        folds.iter().enumerate().filter_map(move |(n, fold)| {
            let start = *fold.starts.get(turn)?;
            Some((n, start..fold.starts.get(turn + 1).copied().unwrap_or((fold.end + 1).min(len))))
        })
    }

    fn table_row(&self, number: usize, folds: &[Fold], turn: usize, len: usize) -> VisualRow {
        let count = folds.iter().map(|f| f.starts.len()).max().unwrap_or(1);
        let turn = turn.min(count - 1);
        let first = |turn| Self::cells(folds, turn, len).next();
        let range = first(turn).map_or(0..0, |(n, range)| range.start..range.end.min(folds[n].end));
        VisualRow {
            key: RowKey { line: number, part: Part::Text(range.start) },
            range,
            next: first(turn + 1).map(|(_, range)| range.start),
            len,
            turn: Some((turn, count)),
        }
    }

    /// つないだ行の `at` のある段。折り返した所は次の段の始まり。行の長さを越えていれば、最後の段。
    fn text_row(&self, number: usize, at: usize) -> VisualRow {
        let line = self.line(number);
        if let Some(folds) = self.folds(number, &line) {
            let fold = folds.partition_point(|f| f.starts[0] <= at).checked_sub(1).map(|n| &folds[n]);
            let turn = fold.map_or(0, |f| f.starts.partition_point(|s| *s <= at) - 1);
            let turn = if at > line.len() { usize::MAX } else { turn };
            return self.table_row(number, &folds, turn, line.len());
        }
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
        let next = (range.end < len).then_some(range.end);
        VisualRow {
            key: RowKey { line: number, part: Part::Text(range.start) },
            range,
            next,
            len,
            turn: None,
        }
    }

    /// 今ある段のうち、`key` のものか、いちばん近いもの。
    fn row(&self, key: RowKey) -> VisualRow {
        let block = VisualRow { key, range: 0..0, next: None, len: 0, turn: None };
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

    /// 行に置いた絵。
    pub fn picture(&self, line: usize) -> Option<&FittedPicture> {
        let at = self.pictures.binary_search_by_key(&line, |picture| picture.line).ok()?;
        Some(&self.pictures[at])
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
        let shown = self.whole(&row, &line);
        shown.0.last().map_or(line.end, |last| line.to_text(self.limit(&row, &line, last)))
    }

    /// 範囲の中でカーソルを置ける、いちばん右。続きが次の段にあるなら、最後の文字の前。
    fn limit(&self, row: &VisualRow, line: &Line<'_>, range: &Range<usize>) -> usize {
        let shown = line.slice(range.clone());
        let is_folded = match row.turn {
            Some(_) => !shown.ends_with('\t') && range.end < line.len(),
            None => row.wraps() && range.end == row.range.end,
        };
        if is_folded {
            let text = Text::from(&*shown);
            return range.start + text.prev_grapheme(text.len()).unwrap_or(0);
        }
        // 欄の区切りの上には置かない
        range.end - usize::from(row.turn.is_some() && shown.ends_with('\t'))
    }

    /// 次の段が始まる本文の位置。
    pub fn next_start(&self, row: &VisualRow) -> usize {
        self.line(row.line()).to_text(row.next.unwrap_or(row.range.end))
    }

    /// 段の全体。
    fn whole(&self, row: &VisualRow, line: &Line<'_>) -> Shown {
        let cells = row.turn.and_then(|(turn, _)| {
            let folds = self.folds(row.line(), line)?;
            Some(Self::cells(&folds, turn, line.len()).map(|(_, range)| range).collect())
        });
        Shown(cells.unwrap_or_else(|| vec![row.range.clone()]))
    }

    /// 1 段に出す範囲。折り返さない長い行は、`cursor` のある付近だけにする。
    pub fn shown(&self, row: &VisualRow, cursor: usize) -> Shown {
        let range = row.range.clone();
        let line = self.line(row.line());
        if range.len() <= MAX_ROW_BYTES || row.turn.is_some() {
            return self.whole(row, &line);
        }
        // 始まりを半分の単位でそろえ、カーソルが 1 文字動くたびに段の中身が変わらないようにする
        let step = MAX_ROW_BYTES / 2;
        let caret = (line.start..=line.end).contains(&cursor).then(|| line.caret(cursor));
        let col = caret.filter(|c| (range.start..=range.end).contains(c)).map_or(0, |c| c - range.start);
        let from = range.start + (col / step).saturating_sub(1) * step;
        // どちらの端も文字の途中なら外へ広げる。縮めると、端にいるカーソルが外に出る
        let shown = line.floor(from)..line.ceil((from + MAX_ROW_BYTES).min(range.end));
        Shown(vec![shown])
    }

    /// 段に出す本文の範囲。表の段では、間にある見えない所も含む。
    pub fn shown_text(&self, row: &VisualRow, cursor: usize) -> Range<usize> {
        let row = self.beside(row);
        let (line, shown) = (self.line(row.line()), self.shown(&row, cursor));
        line.to_text(shown.start())..line.to_text(shown.end())
    }

    /// 段に出す文字。
    pub fn slice(&self, row: &VisualRow, shown: &Shown) -> String {
        let line = self.line(row.line());
        shown.ranges().map(|range| line.slice(range).into_owned()).collect()
    }

    /// 段に出す文字の置き方。`text` は `slice` のもの。
    pub fn arrange(&self, row: &VisualRow, shown: &Shown, text: &str) -> Arrangement {
        let Some(form) = self.form.as_ref().filter(|_| row.is_text()) else { return Arrangement::default() };
        let look = form.look(row.line());
        let (size, left) = (look.size, form.left(look));
        let line = self.line(row.line());
        let width = |text: &str| size * self.measure.width(text);
        if let Some(((turn, _), columns)) = row.turn.zip(form.columns(look)) {
            let folds = self.folds(row.line(), &line);
            let numbers = folds.iter().flat_map(|f| Self::cells(f, turn, line.len()).map(|(n, _)| n));
            let cells = numbers.zip(shown.offsets()).filter_map(|(n, (start, range))| {
                let column = columns.get(n)?;
                let room = || column.width - width(text[start..start + range.len()].trim_end());
                let shift = match column.align {
                    Align::Left => 0.,
                    Align::Center => room().max(0.) / 2.,
                    Align::Right => room().max(0.),
                };
                Some(Cell { start, x: column.x + shift })
            });
            return Arrangement { size, cells: cells.collect() };
        }
        let mark = if row.is_first() { self.mark(row.line(), &line).min(text.len()) } else { 0 };
        let mut cells = vec![Cell { start: mark, x: left }];
        if mark > 0 {
            cells.insert(0, Cell { start: 0, x: (left - width(&text[..mark])).max(0.) });
        }
        Arrangement { size, cells }
    }

    /// 段に添える線と地。
    pub fn strokes(&self, row: &VisualRow) -> Vec<Stroke> {
        let form = self.form.as_ref().filter(|_| row.is_text());
        form.map(|form| form.strokes(form.look(row.line()), !row.wraps())).unwrap_or_default()
    }

    /// カーソルの、段に出す文字の中の位置。
    pub fn caret_in(&self, row: &VisualRow, shown: &Shown, cursor: usize) -> usize {
        shown.offset(self.line(row.line()).caret(cursor))
    }

    /// 段に続きが無いか、折り返した所で切れているときの、段の終わりの本文の位置。表の途中の段には無い。
    pub fn close_of(&self, row: &VisualRow, shown: &Shown) -> Option<usize> {
        (row.turn.is_none() || !row.wraps()).then(|| self.line(row.line()).to_text(shown.end()))
    }

    /// 段の左端から `x` にある本文の位置。次の段へ続くなら、段の右は最後の文字の前になる。
    pub fn byte_at(&self, row: &VisualRow, cursor: usize, x: f32) -> usize {
        let row = self.beside(row);
        let shown = self.shown(&row, cursor);
        let text = self.slice(&row, &shown);
        let (part, within) = self.arrange(&row, &shown, &text).place_at(&text, x, &*self.measure);
        let line = self.line(row.line());
        let (start, range) = shown.at(part);
        line.to_text((range.start + part - start + within).min(self.limit(&row, &line, range)))
    }
}
