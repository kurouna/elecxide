//! 表示する内容。画面の作り方 (gpui かどうか) も実際の色も知らない。

use std::ops::Range;

use constants::display::{BRACKET_SCAN_BYTES, CANDIDATE_ROWS, COLUMN_SCAN_BYTES};
use style::Face;
use text::{Pattern, Text};
use transform::Rectangle;

use crate::command::Candidate;
use crate::display::{self, Rows, VisualRow};
use crate::editor::Editor;
use crate::event::Preedit;
use crate::host::TextMeasure;
use crate::input::mode::Mode;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::listing::Listing;
use crate::model::view::{Anchor, View};
use crate::window::layout::{Rect, WindowId};

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub windows: Vec<WindowFrame>,
    pub bottom: Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowFrame {
    pub id: WindowId,
    pub is_active: bool,
    pub rect: Rect,
    /// 本文の左の余白 (行番号を含む)。
    pub gutter: f32,
    pub rows: Vec<Row>,
    /// 最初の段が上に隠れている高さ。段の高さに対する割合。
    pub hidden: f32,
    pub cursor: Option<Cursor>,
    /// 本文の上に重ねる文字。
    pub labels: Vec<Label>,
    pub mode_line: ModeLine,
    /// 画面に収まる量と、進み具合 (0〜1)。1 画面に収まるなら `None`。
    pub scroll: Option<(f64, f64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// 0 から始まる行の番号。
    pub line: usize,
    /// 行の中で、この段が始まる位置。折り返した段と長い行は、途中から始まる。
    pub start: usize,
    pub text: String,
    /// 後のものほど手前。背景と文字の色は別々に重なる。
    pub spans: Vec<(Range<usize>, Face)>,
    /// 同じ行が次の段へ続く。
    pub wraps: bool,
    /// 行番号。出さないときと、折り返した 2 段目以後は `None`。
    pub number: Option<usize>,
    /// 左へずらす幅。
    pub scroll_x: f32,
    pub is_current: bool,
    /// 選択が次の行へ続く。空の行でも選ばれていることが見えるようにする。
    pub region_continues: bool,
}

/// 段の中の位置に重ねる文字。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub row: usize,
    pub byte: usize,
    pub text: String,
}

/// 段の番号と、段の中のバイト位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub byte: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeLine {
    pub name: String,
    pub is_modified: bool,
    pub is_read_only: bool,
    /// 1 から始まる行と桁。桁は、行がとても長いと数えない。
    pub line: usize,
    pub column: Option<usize>,
    /// 全体のどこを見ているか。`All`、`Top`、`Bot`、`42%`。
    pub place: String,
    pub encoding: String,
    pub line_ending: &'static str,
    pub language: &'static str,
    pub is_overwrite: bool,
}

/// いちばん下の行。
#[derive(Clone, Debug, PartialEq)]
pub enum Bottom {
    Echo(String),
    Prompt {
        label: String,
        /// 打ち込んでいる内容。
        input: Row,
        /// `input` の中のカーソル。
        cursor: usize,
        notice: Option<String>,
        popup: Popup,
    },
}

/// 縦に並べる候補。見せる分だけを持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Popup {
    pub items: Vec<String>,
    /// `items` の中で選ばれているもの。
    pub selected: Option<usize>,
    pub total: usize,
}

impl Popup {
    /// 選んだものが見えるように、一度に見せる分を切り出す。
    fn new<'a>(all: impl ExactSizeIterator<Item = &'a str>, selected: Option<usize>) -> Self {
        let total = all.len();
        let page = selected.unwrap_or(0) / CANDIDATE_ROWS * CANDIDATE_ROWS;
        let items = all.skip(page).take(CANDIDATE_ROWS).map(str::to_owned).collect();
        Self { items, selected: selected.map(|s| s - page), total }
    }
}

/// ペインに出す印。
struct Marks<'a> {
    is_active: bool,
    /// 色を付ける行。
    current_line: Option<usize>,
    region: Option<Range<usize>>,
    rectangle: Option<Rectangle>,
    /// 一致をすべて示す。
    pattern: Option<&'a Pattern>,
    /// いちばん手前に出すもの。
    over: Vec<(Range<usize>, Face)>,
}

impl Editor {
    /// いま表示する内容。見えている段だけを組むので、本文の大きさによらない。
    pub fn frame(&self, measure: &dyn TextMeasure) -> Frame {
        let windows = self.windows.rects(self.window_area()).into_iter();
        let windows = windows.filter_map(|(id, rect)| self.window_frame(id, rect, measure)).collect();
        Frame { windows, bottom: self.bottom() }
    }

    /// 見えている本文の範囲。色分けを頼む範囲になる。
    pub fn visible_ranges(&self, measure: &dyn TextMeasure) -> Vec<(BufferId, Range<usize>)> {
        let ranges = self.windows.ids().into_iter().filter_map(|id| {
            let view = self.windows.view(id)?;
            let rows = Rows::new(self.buffers[view.buffer].text(), self.screen(id, measure), measure);
            let first = rows.row_at(view.top.at);
            let (last, _) = rows.walk(&first, rows.screen.rows.ceil() as i64);
            let start = rows.shown(&first, Some(view.cursor)).start;
            Some((view.buffer, start..rows.shown(&last, Some(view.cursor)).end))
        });
        ranges.collect()
    }

    /// 選んでいるペインの本文に、いま差し込んで見せる変換中の文字。
    pub(crate) fn composing(&self) -> &str {
        if self.mode.prompt().is_some() { "" } else { &self.keyboard.preedit.text }
    }

    /// 変換エンジンの候補。カーソルのそばに出す。
    pub fn preedit_popup(&self) -> Option<Popup> {
        let p = &self.keyboard.preedit;
        (!p.candidates.is_empty()).then(|| Popup::new(p.candidates.iter().map(String::as_str), p.selected))
    }

    pub fn preedit(&self) -> &Preedit {
        &self.keyboard.preedit
    }

    /// 本文の左の余白。行番号を出すなら、桁の増減で揺れないよう最低 3 桁分を取る。
    pub(crate) fn gutter(&self, buffer: &Buffer, measure: &dyn TextMeasure) -> f32 {
        let digit = measure.x_at("0", 1);
        if !self.settings().line_numbers {
            return digit / 2.;
        }
        let digits = buffer.text().line_count().ilog10() + 1;
        digit * (digits.max(3) + 2) as f32
    }

    fn window_frame(&self, id: WindowId, rect: Rect, measure: &dyn TextMeasure) -> Option<WindowFrame> {
        let view = self.windows.view(id)?;
        let buffer = &self.buffers[view.buffer];
        let is_active = id == self.windows.active();
        let visual = Rows::new(buffer.text(), self.screen(id, measure), measure);
        let (rows, cursor) = self.visible_rows(&visual, view, &self.marks(view, is_active));
        let labels = self.labels(id, buffer.text(), &rows);
        Some(WindowFrame {
            id,
            is_active,
            rect,
            gutter: self.gutter(buffer, measure),
            rows,
            hidden: view.top.hidden as f32,
            cursor,
            labels,
            mode_line: self.mode_line(buffer, view, &visual),
            scroll: display::scroll_state(&visual, view),
        })
    }

    /// `rows` の中にある、飛び先のラベル。
    fn labels(&self, window: WindowId, text: &Text, rows: &[Row]) -> Vec<Label> {
        let Mode::Jump(jump) = &self.mode else { return Vec::new() };
        let starts: Vec<_> = rows.iter().map(|r| text.line_start(r.line) + r.start).collect();
        let places = jump.remaining().filter(|(_, place)| place.window == window);
        let labels = places.filter_map(|(label, place)| {
            let at = place.at.at();
            let row = starts.partition_point(|start| *start <= at).checked_sub(1)?;
            let byte = at - starts[row];
            (byte < rows[row].text.len()).then(|| Label { row, byte, text: label.to_owned() })
        });
        labels.collect()
    }

    /// 見えている段と、その中のカーソル。
    fn visible_rows(&self, visual: &Rows<'_>, view: &View, marks: &Marks<'_>) -> (Vec<Row>, Option<Cursor>) {
        let count = (view.top.hidden + f64::from(visual.screen.rows)).ceil() as usize;
        let at_cursor = visual.row_at(view.cursor);
        let is_composing = marks.is_active && !self.composing().is_empty();
        let mut rows: Vec<Row> = Vec::with_capacity(count);
        let mut cursor = None;
        let mut next = Some(visual.row_at(view.top.at));
        while let Some(at) = next.take_if(|_| rows.len() < count) {
            if at != at_cursor {
                rows.push(self.row(&at, visual.shown(&at, Some(view.cursor)), view, marks));
                next = visual.next(&at);
                continue;
            }
            let shown = if is_composing && visual.is_wrapping() {
                at.range.start..visual.segment_end(&at)
            } else {
                visual.shown(&at, Some(view.cursor))
            };
            let mut row = self.row(&at, shown.clone(), view, marks);
            row.scroll_x = view.scroll_x;
            let mut byte = view.cursor - shown.start;
            if is_composing {
                byte = insert_preedit(&mut row, byte, &self.keyboard.preedit);
            }
            // 変換中の文字で溢れた分は、次の段へ送る
            let breaks = if is_composing { visual.breaks(&row.text) } else { Vec::new() };
            let index = breaks.partition_point(|b| *b <= byte);
            let start = index.checked_sub(1).map_or(0, |i| breaks[i]);
            cursor = Some(Cursor { row: rows.len() + index, byte: byte - start });
            let last = if shown.end > at.range.end { visual.row_at(shown.end) } else { at };
            next = if last.range.start == shown.end && last.range.end > shown.end {
                Some(last)
            } else {
                visual.next(&last)
            };
            rows.extend(split(row, &breaks));
        }
        rows.truncate(count);
        let cursor = cursor.filter(|c| c.row < rows.len());
        (rows, cursor)
    }

    fn row(&self, at: &VisualRow, shown: Range<usize>, view: &View, marks: &Marks<'_>) -> Row {
        let text = self.buffers[view.buffer].text();
        let mut row = Row {
            line: at.line,
            start: at.offset() + (shown.start - at.range.start),
            text: text.slice(shown.clone()).into_owned(),
            spans: Vec::new(),
            wraps: at.wraps(),
            number: (self.settings().line_numbers && at.is_first()).then_some(at.line + 1),
            scroll_x: 0.,
            is_current: marks.current_line == Some(at.line),
            region_continues: marks.region.as_ref().is_some_and(|r| r.contains(&shown.end)),
        };
        self.paint(&mut row, view.buffer, &shown, marks);
        row
    }

    /// ペインに出す印。段ごとに探し直さないよう、画面につき 1 度だけ求める。
    fn marks(&self, view: &View, is_active: bool) -> Marks<'_> {
        let text = self.buffers[view.buffer].text();
        let mut marks = Marks {
            is_active,
            current_line: (is_active && self.settings().highlight_line).then(|| text.line_of(view.cursor)),
            region: view.region(text).filter(|_| !view.is_rectangle()),
            rectangle: view.rectangle(text, self.settings().tab_width),
            pattern: None,
            over: Vec::new(),
        };
        let buffer = &self.buffers[view.buffer];
        if let Some(line) = buffer.listing.as_ref().and_then(Listing::current_line) {
            marks.over.push((text.line_range(line), Face::Selected));
        }
        if let Some((_, locus)) = self.display.locus.as_ref().filter(|(id, _)| *id == view.buffer) {
            marks.over.push((locus.range(), Face::CurrentMatch));
        }
        if !is_active {
            return marks;
        }
        match &self.mode {
            Mode::Search(s) => {
                marks.pattern = s.pattern.as_ref();
                marks.over.extend(s.at().map(|at| (at, Face::CurrentMatch)));
            }
            Mode::Replace(r) => {
                marks.pattern = Some(&r.pattern);
                marks.over.push((r.at.range(), Face::CurrentMatch));
            }
            Mode::Edit | Mode::Prompt(_) | Mode::Jump(_) | Mode::Transient(_) => {}
        }
        if self.settings().show_paren && marks.pattern.is_none() {
            match matching_bracket(text, view.cursor) {
                Some((at, Some(other))) => marks.over.extend([(at, Face::Paren), (other, Face::Paren)]),
                Some((at, None)) => marks.over.push((at, Face::ParenMismatch)),
                None => {}
            }
        }
        marks
    }

    /// 段に色を付ける。後に加えたものほど手前に出る。
    fn paint(&self, row: &mut Row, buffer: BufferId, range: &Range<usize>, marks: &Marks<'_>) {
        let text = self.buffers[buffer].text();
        let mut add = |at: Range<usize>, face: Face| {
            let at = at.start.max(range.start)..at.end.min(range.end);
            if at.start < at.end {
                row.spans.push((at.start - range.start..at.end - range.start, face));
            }
        };
        // 一覧の色は中身の一部なので、色分けを切っても残す
        let is_colored = self.settings().font_lock || self.buffers[buffer].kind == BufferKind::Listing;
        if is_colored {
            let colors = self.buffers[buffer].highlights.within(range.clone());
            colors.for_each(|(at, face)| add(at.clone(), *face));
        }
        if let Some(region) = &marks.region {
            add(region.clone(), Face::Region);
        }
        if let Some(rectangle) = marks.rectangle.as_ref().filter(|r| r.lines.contains(&row.line)) {
            rectangle.range_in(text, row.line).into_iter().for_each(|at| add(at, Face::Region));
        }
        if let Some(pattern) = marks.pattern {
            let source = text.slice(range.clone());
            for m in pattern.matches_in(&source) {
                add(range.start + m.start..range.start + m.end, Face::Match);
            }
        }
        for (at, face) in &marks.over {
            add(at.clone(), *face);
        }
    }

    fn mode_line(&self, buffer: &Buffer, view: &View, rows: &Rows<'_>) -> ModeLine {
        let text = buffer.text();
        let at = text.line_col(view.cursor);
        let column = (at.col <= COLUMN_SCAN_BYTES).then(|| {
            let line = text.slice(view.cursor - at.col..view.cursor);
            text::display_width(&line, self.settings().tab_width) + 1
        });
        let end = rows.bottom(0.);
        let is_top = view.top == Anchor::default();
        let is_bottom = (view.top.at, view.top.hidden) >= (end.at, end.hidden);
        let place = match (is_top, is_bottom) {
            (true, true) => "All".into(),
            (true, false) => "Top".into(),
            (false, true) => "Bot".into(),
            (false, false) => format!("{}%", (rows.position(view.top) / rows.position(end) * 100.) as u32),
        };
        ModeLine {
            name: buffer.name.clone(),
            is_modified: buffer.is_modified(),
            is_read_only: buffer.read_only,
            line: at.line + 1,
            column,
            place,
            encoding: buffer.encoding.clone(),
            line_ending: buffer.line_ending.label(),
            language: buffer.language.name,
            is_overwrite: self.keyboard.overwrite,
        }
    }

    fn bottom(&self) -> Bottom {
        if let Some(mb) = self.mode.prompt() {
            let mut input = Row { text: mb.input(), ..Row::default() };
            if let Some(region) = mb.view.region(mb.buffer.text()) {
                input.spans.push((region, Face::Region));
            }
            let cursor = insert_preedit(&mut input, mb.view.cursor, &self.keyboard.preedit);
            return Bottom::Prompt {
                label: mb.label.clone(),
                input,
                cursor,
                notice: mb.notice.clone(),
                popup: Popup::new(mb.candidates.iter().map(Candidate::label), mb.selected),
            };
        }
        if let Some(message) = &self.notes.echo {
            return Bottom::Echo(message.clone());
        }
        if let Some(search) = self.mode.search() {
            let error = search.error.as_ref().map(|e| format!("  [{e}]")).unwrap_or_default();
            return Bottom::Echo(format!("{}{}{error}", search.label(), search.query));
        }
        Bottom::Echo(self.mode.hint().to_owned())
    }
}

/// 段を `breaks` の位置で分ける。行番号は最初の段にだけ残る。
fn split(row: Row, breaks: &[usize]) -> Vec<Row> {
    if breaks.is_empty() {
        return vec![row];
    }
    let cuts: Vec<_> = [0].into_iter().chain(breaks.iter().copied()).chain([row.text.len()]).collect();
    let last = cuts.len() - 2;
    let part = |(i, cut): (usize, &[usize])| {
        let (from, to) = (cut[0], cut[1]);
        let clip = |(at, face): &(Range<usize>, Face)| {
            let (start, end) = (at.start.max(from), at.end.min(to));
            (start < end).then(|| (start - from..end - from, *face))
        };
        Row {
            start: row.start + from,
            text: row.text[from..to].to_owned(),
            spans: row.spans.iter().filter_map(clip).collect(),
            wraps: i < last || row.wraps,
            number: row.number.filter(|_| i == 0),
            region_continues: i == last && row.region_continues,
            ..row
        }
    };
    cuts.windows(2).enumerate().map(part).collect()
}

/// 変換中の文字を段に差し込む。返すのは、カーソルを置く位置 (変換の対象があればその頭)。
fn insert_preedit(row: &mut Row, at: usize, preedit: &Preedit) -> usize {
    if preedit.text.is_empty() {
        return at;
    }
    let len = preedit.text.len();
    row.text.insert_str(at, &preedit.text);
    for (range, _) in &mut row.spans {
        if range.start >= at {
            range.start += len;
        }
        if range.end > at {
            range.end += len;
        }
    }
    row.spans.push((at..at + len, Face::Preedit));
    match &preedit.target {
        Some(target) if target.end <= len => {
            row.spans.push((at + target.start..at + target.end, Face::PreeditTarget));
            at + target.start
        }
        _ => at + len,
    }
}

const BRACKETS: &[(char, char)] =
    &[('(', ')'), ('[', ']'), ('{', '}'), ('「', '」'), ('『', '』'), ('（', '）'), ('【', '】')];

/// カーソルのすぐ後ろの開き括弧か、すぐ前の閉じ括弧と、その相手。相手が範囲内に無ければ `None`。
fn matching_bracket(text: &Text, cursor: usize) -> Option<(Range<usize>, Option<Range<usize>>)> {
    let after = text.char_at(cursor).and_then(|c| BRACKETS.iter().find(|(open, _)| *open == c));
    if let Some(&(open, close)) = after {
        let end = text.floor((cursor + BRACKET_SCAN_BYTES).min(text.len()));
        let mut depth = 0;
        let mut at = cursor;
        for chunk in text.chunks(cursor..end) {
            for (i, c) in chunk.char_indices() {
                depth += i32::from(c == open) - i32::from(c == close);
                if depth == 0 {
                    return Some((cursor..cursor + open.len_utf8(), Some(at + i..at + i + c.len_utf8())));
                }
            }
            at += chunk.len();
        }
        return Some((cursor..cursor + open.len_utf8(), None));
    }
    let &(open, close) =
        text.char_before(cursor).and_then(|c| BRACKETS.iter().find(|(_, close)| *close == c))?;
    let start = text.floor(cursor.saturating_sub(BRACKET_SCAN_BYTES));
    let mut depth = 0;
    for (i, c) in text.slice(start..cursor).char_indices().rev() {
        depth += i32::from(c == close) - i32::from(c == open);
        if depth == 0 {
            return Some((cursor - close.len_utf8()..cursor, Some(start + i..start + i + c.len_utf8())));
        }
    }
    Some((cursor - close.len_utf8()..cursor, None))
}
