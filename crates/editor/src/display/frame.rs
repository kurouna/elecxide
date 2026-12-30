//! 表示する内容。画面の作り方 (gpui かどうか) も実際の色も知らない。

use std::ops::Range;

use constants::display::{BRACKET_SCAN_BYTES, CANDIDATE_ROWS, COLUMN_SCAN_BYTES};
use style::Face;
use text::{Pattern, Text, Wrap};
use transform::Rectangle;

use crate::command::Candidate;
use crate::display::blocks::BlockRow;
use crate::display::{self, Piece, Rows, VisualRow};
use crate::editor::{Editor, Place};
use crate::event::{Action, Preedit};
use crate::input::mode::Mode;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::listing::Listing;
use crate::model::view::View;
use crate::outside::host::TextMeasure;
use crate::window::layout::{Rect, WindowId};
use crate::window::windows::Border;

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// 開いているファイルのタブ。出さない設定なら `None`。
    pub tabs: Option<TabBar>,
    pub windows: Vec<WindowFrame>,
    pub borders: Vec<Border>,
    pub bottom: Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowFrame {
    pub id: WindowId,
    pub buffer: BufferId,
    pub is_active: bool,
    /// サイドバーの中身。
    pub is_panel: bool,
    pub rect: Rect,
    /// `rect` のうち、本文の段が並ぶ所。残りの 1 行がモードラインで、サイドバーでは題として上にある。
    pub body: Rect,
    /// 本文だけの書体。空なら設定に従う。
    pub fonts: Vec<String>,
    /// 本文の左の余白 (行番号を含む)。
    pub gutter: f32,
    /// 本文の全体の行数。
    pub line_count: usize,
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
    /// 段の端から端までの色。
    pub tint: Option<Face>,
    /// 本文に無い、足した段。
    pub is_inserted: bool,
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

/// 本文の上に並ぶタブ。
#[derive(Clone, Debug, PartialEq)]
pub struct TabBar {
    pub rect: Rect,
    pub tabs: Vec<Tab>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub buffer: BufferId,
    pub title: String,
    pub is_modified: bool,
    /// 最後に選んだ本文のペインに出ている。
    pub is_shown: bool,
}

/// 並べて出す文字のひとまとまり。`action` があれば押せる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub action: Option<Action>,
}

impl Segment {
    fn plain(text: impl Into<String>) -> Self {
        Self { text: text.into(), action: None }
    }

    fn command(text: impl Into<String>, command: &'static str) -> Self {
        Self { text: text.into(), action: Some(Action::Command(command)) }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModeLine {
    /// サイドバーなら、出したままにするか。
    pub pinned: Option<bool>,
    /// 折り返し方。折り返さなければ `None`。
    pub wrap: Option<&'static str>,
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

const WRAPS_WORDS: &str = "Word";

impl ModeLine {
    /// 左に寄せるものと、右に寄せるもの。
    pub fn segments(&self) -> [Vec<Segment>; 2] {
        if let Some(is_pinned) = self.pinned {
            let pin = Segment::command(if is_pinned { "unpin" } else { "pin" }, "panel-toggle-pin");
            return [vec![Segment::plain(&self.name)], vec![pin, Segment::command("×", "delete-window")]];
        }
        let state = match (self.is_read_only, self.is_modified) {
            (true, _) => "%%",
            (false, true) => "**",
            (false, false) => "--",
        };
        let column = self.column.map_or("??".into(), |c| c.to_string());
        let mut left = vec![
            Segment::plain(state),
            Segment::plain(&self.name),
            Segment::plain(format!("L{}:C{column}", self.line)),
            Segment::plain(&self.place),
        ];
        left.extend(self.is_overwrite.then(|| Segment::command("Ovwrt", "toggle-overwrite-mode")));
        let wrap = self.wrap.map(|wrap| {
            let is_word = wrap == WRAPS_WORDS;
            Segment::command(wrap, if is_word { "visual-line-mode" } else { "toggle-truncate-lines" })
        });
        let right = [
            Segment::command(self.language, "set-highlight-mode"),
            Segment::command(&self.encoding, "set-encoding"),
            Segment::command(self.line_ending, "set-line-terminator"),
        ];
        [left, wrap.into_iter().chain(right).collect()]
    }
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
#[derive(Default)]
struct Marks<'a> {
    /// 色を付ける行。
    current_line: Option<(usize, Face)>,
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
        let windows = self.rects().into_iter();
        let windows = windows.filter_map(|(id, rect)| self.window_frame(id, rect, measure)).collect();
        let borders = self.windows.borders(self.window_area(), self.header_height());
        Frame { tabs: self.tab_bar(), windows, borders, bottom: self.bottom(measure) }
    }

    fn tab_bar(&self) -> Option<TabBar> {
        let height = self.header_height();
        let shown = self.windows.target_view().buffer;
        let tab = |id: &BufferId| {
            let buffer = &self.buffers[*id];
            let is_modified = buffer.is_modified();
            Tab { buffer: *id, title: buffer.name.clone(), is_modified, is_shown: *id == shown }
        };
        (height > 0.).then(|| TabBar {
            rect: self.windows.header(self.window_area(), height),
            tabs: self.buffers.tabs().iter().map(tab).collect(),
        })
    }

    /// 見えている本文の範囲。色分けを頼む範囲になる。
    pub fn visible_ranges(&self, measure: &dyn TextMeasure) -> Vec<(BufferId, Range<usize>)> {
        let ranges = self.windows.ids().into_iter().filter_map(|id| {
            let view = self.windows.view(id)?;
            let layout = self.layout(Place::Window(id), measure);
            let rows = Rows::new(self.buffers[view.buffer].text(), layout);
            let first = rows.top(&view.top);
            let (last, _) = rows.walk(&first, rows.screen.rows.ceil() as i64);
            Some((
                view.buffer,
                rows.shown_text(&first, view.cursor).start..rows.shown_text(&last, view.cursor).end,
            ))
        });
        ranges.collect()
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
        if !self.settings().line_numbers || buffer.kind == BufferKind::Panel {
            return digit / 2.;
        }
        let digits = buffer.text().line_count().ilog10() + 1;
        digit * (digits.max(3) + 2) as f32
    }

    fn window_frame(&self, id: WindowId, rect: Rect, measure: &dyn TextMeasure) -> Option<WindowFrame> {
        let view = self.windows.view(id)?;
        let buffer = &self.buffers[view.buffer];
        let is_active = id == self.windows.focus();
        let visual = Rows::new(buffer.text(), self.layout(Place::Window(id), measure));
        let (rows, cursor) = self.visible_rows(&visual, view, &self.marks(view, is_active));
        let labels = self.labels(id, buffer.text(), &rows);
        Some(WindowFrame {
            id,
            buffer: view.buffer,
            is_active,
            is_panel: buffer.kind == BufferKind::Panel,
            rect,
            body: self.body(id),
            fonts: buffer.fonts.clone(),
            line_count: buffer.text().line_count(),
            gutter: visual.screen.gutter,
            rows,
            hidden: view.top.hidden as f32,
            cursor,
            labels,
            mode_line: self.mode_line(id, buffer, view, &visual),
            scroll: display::scroll_state(&visual, view),
        })
    }

    /// `rows` の中にある、飛び先のラベル。
    fn labels(&self, window: WindowId, text: &Text, rows: &[Row]) -> Vec<Label> {
        let Mode::Jump(jump) = &self.mode else { return Vec::new() };
        let shown: Vec<_> = rows.iter().enumerate().filter(|(_, r)| !r.is_inserted).collect();
        let starts: Vec<_> = shown.iter().map(|(_, r)| text.line_start(r.line) + r.start).collect();
        let places = jump.remaining().filter(|(_, place)| place.window == window);
        let labels = places.filter_map(|(label, place)| {
            let at = place.at.at();
            let nearest = starts.partition_point(|start| *start <= at).checked_sub(1)?;
            let (byte, (row, shown)) = (at - starts[nearest], shown[nearest]);
            (byte < shown.text.len()).then(|| Label { row, byte, text: label.to_owned() })
        });
        labels.collect()
    }

    /// 見えている段と、その中のカーソル。
    fn visible_rows(&self, visual: &Rows<'_>, view: &View, marks: &Marks<'_>) -> (Vec<Row>, Option<Cursor>) {
        let count = (view.top.hidden + f64::from(visual.screen.rows)).ceil() as usize;
        let at_cursor = visual.row_at(view.cursor);
        let mut rows = Vec::with_capacity(count);
        let mut cursor = None;
        let mut next = Some(visual.top(&view.top));
        while let Some(at) = next.take_if(|_| rows.len() < count) {
            next = visual.next(&at);
            let shown = visual.shown(&at, view.cursor);
            let mut row = self.row(visual, &at, shown.clone(), &self.buffers[view.buffer], marks);
            if at == at_cursor {
                row.scroll_x = view.scroll_x;
                cursor = Some(Cursor { row: rows.len(), byte: visual.caret_in(&at, &shown, view.cursor) });
            }
            rows.push(row);
        }
        (rows, cursor)
    }

    /// 段の中身。`shown` は、つないだ行の中の範囲。
    fn row(
        &self,
        visual: &Rows<'_>,
        at: &VisualRow,
        shown: Range<usize>,
        buffer: &Buffer,
        marks: &Marks<'_>,
    ) -> Row {
        if let Some(block) = visual.block(at) {
            let BlockRow { text, spans, tint } = block.clone();
            return Row { line: at.line(), text, spans, tint, is_inserted: true, ..Row::default() };
        }
        let line = visual.line(at.line());
        let mut row = Row {
            line: at.line(),
            start: line.to_text(shown.start) - line.start,
            text: line.slice(shown.clone()).into_owned(),
            wraps: at.wraps(),
            number: (self.settings().line_numbers && at.is_first() && buffer.kind != BufferKind::Panel)
                .then_some(at.line() + 1),
            tint: marks.current_line.filter(|(line, _)| *line == at.line()).map(|(_, face)| face),
            region_continues: marks.region.as_ref().is_some_and(|r| r.contains(&line.to_text(shown.end))),
            ..Row::default()
        };
        let mut offset = 0;
        for piece in line.pieces(shown) {
            let len = match piece {
                Piece::Text(range) => {
                    self.paint(&mut row, offset, buffer, &range, marks);
                    range.len()
                }
                Piece::Inline(n, range) => {
                    let spans = line.inlines[n].spans.iter();
                    row.spans.extend(spans.filter_map(|(at, face)| {
                        let (start, end) = (at.start.max(range.start), at.end.min(range.end));
                        let shift = |at: usize| offset + at - range.start;
                        (start < end).then(|| (shift(start)..shift(end), *face))
                    }));
                    range.len()
                }
            };
            offset += len;
        }
        row
    }

    /// ペインに出す印。段ごとに探し直さないよう、画面につき 1 度だけ求める。
    fn marks(&self, view: &View, is_active: bool) -> Marks<'_> {
        let buffer = &self.buffers[view.buffer];
        let text = buffer.text();
        // サイドバーでは、行がひとまとまりの項目になる
        let line_face = match (buffer.kind == BufferKind::Panel, is_active) {
            (true, true) => Some(Face::Selected),
            (true, false) => Some(Face::CurrentLine),
            (false, _) => (is_active && self.settings().highlight_line).then_some(Face::CurrentLine),
        };
        let mut marks = Marks {
            current_line: line_face.map(|face| (text.line_of(view.cursor), face)),
            region: view.region(text).filter(|_| !view.is_rectangle()),
            rectangle: view.rectangle(text, self.settings().tab_width),
            pattern: None,
            over: Vec::new(),
        };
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

    /// 段の `offset` から始まる本文に色を付ける。後に加えたものほど手前に出る。
    fn paint(&self, row: &mut Row, offset: usize, buffer: &Buffer, range: &Range<usize>, marks: &Marks<'_>) {
        let text = buffer.text();
        let mut add = |at: Range<usize>, face: Face| {
            let at = at.start.max(range.start)..at.end.min(range.end);
            if at.start < at.end {
                row.spans.push((offset + at.start - range.start..offset + at.end - range.start, face));
            }
        };
        // 一覧の色は中身の一部なので、色分けを切っても残す
        let is_colored =
            self.settings().font_lock || matches!(buffer.kind, BufferKind::Listing | BufferKind::Panel);
        if is_colored {
            let colors = buffer.highlights.within(range.clone());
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

    fn mode_line(&self, window: WindowId, buffer: &Buffer, view: &View, rows: &Rows<'_>) -> ModeLine {
        let text = buffer.text();
        let at = text.line_col(view.cursor);
        let column = (at.col <= COLUMN_SCAN_BYTES).then(|| {
            let line = text.slice(view.cursor - at.col..view.cursor);
            text::display_width(&line, self.settings().tab_width) + 1
        });
        let end = rows.bottom(0.);
        let is_top = rows.is_top(&view.top);
        let is_bottom = !rows.is_below(&end, &view.top);
        let place = match (is_top, is_bottom) {
            (true, true) => "All".into(),
            (true, false) => "Top".into(),
            (false, true) => "Bot".into(),
            (false, false) => format!("{}%", (rows.position(&view.top) / rows.position(&end) * 100.) as u32),
        };
        let is_panel = buffer.kind == BufferKind::Panel;
        ModeLine {
            pinned: is_panel.then(|| self.features.panels.is_pinned(window)),
            wrap: rows.screen.wrap.map(|wrap| if wrap == Wrap::Word { WRAPS_WORDS } else { "Wrap" }),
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

    fn bottom(&self, measure: &dyn TextMeasure) -> Bottom {
        if let Some(mb) = self.mode.prompt() {
            let visual = Rows::new(mb.buffer.text(), self.layout(Place::Field, measure));
            let at = visual.row_at(mb.view.cursor);
            let shown = visual.shown(&at, mb.view.cursor);
            let marks = Marks { region: mb.view.region(mb.buffer.text()), ..Marks::default() };
            let input = self.row(&visual, &at, shown.clone(), &mb.buffer, &marks);
            let cursor = visual.caret_in(&at, &shown, mb.view.cursor);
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
