//! 表示する内容。画面の作り方 (gpui かどうか) も実際の色も知らない。

use std::ops::Range;
use std::sync::Arc;

use constants::display::{
    BRACKET_SCAN_BYTES, CANDIDATE_ROWS, PROMPT_MARGIN, RIGHT_MARGIN, SIGN_COLUMNS, TEXT_MARGIN,
};
use document::{LineKind, Picture};
use settings::CursorShape;
use style::Face;
use text::{Pattern, Text};
use transform::Rectangle;

use crate::command::Candidate;
use crate::display::arrange::Arrangement;
use crate::display::blocks::BlockRow;
use crate::display::form::Stroke;
use crate::display::mode_line::ModeLine;
use crate::display::{self, Part, Piece, Rows, Shown, VisualRow};
use crate::editor::{Editor, Place};
use crate::event::{Action, Preedit};
use crate::input::mode::Mode;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::line_marks::LineMarks;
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
    /// いちばん下の行のある所。
    pub bottom_rect: Rect,
    /// 端と文字の間に空ける幅。どの行でも同じにして、文字の始まりを縦にそろえる。
    pub margin: f32,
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
    /// 本文の上と下の余白。上の余白は `body` の中にあり、段はその下から始まる。
    pub edge: f32,
    /// 本文の右の余白。スクロールバーの幅でもある。
    pub right: f32,
    /// 本文の左の余白 (行番号を含む)。
    pub gutter: f32,
    /// `gutter` のうち、`Row::sign` を出す幅。
    pub signs: f32,
    /// 本文の全体の行数。
    pub line_count: usize,
    pub rows: Vec<Row>,
    /// 最初の段が上に隠れている高さ。段の高さに対する割合。
    pub hidden: f32,
    /// 段は、幅に収まるように折り返してある。
    pub is_wrapped: bool,
    pub cursor: Option<Cursor>,
    pub codes: Vec<CodeFrame>,
    pub pictures: Vec<PictureFrame>,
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
    /// 行番号の横に出す字と、その色。
    pub sign: Option<(char, Face)>,
    /// 左へずらす幅。
    pub scroll_x: f32,
    /// 段の端から端までの色。
    pub tint: Option<Face>,
    /// 本文に無い、足した段。
    pub is_inserted: bool,
    /// 右の端に寄せて出す文字。
    pub tail: Option<(String, Face)>,
    /// 選択が次の行へ続く。空の行でも選ばれていることが見えるようにする。
    pub region_continues: bool,
    pub arrangement: Arrangement,
    /// 文字の後ろに描く線と地。横位置は、段の左端から。
    pub strokes: Vec<Stroke>,
    /// 押せる文字。
    pub spots: Vec<(Range<usize>, Action)>,
}

/// 一部でも見えている絵。
#[derive(Clone, Debug, PartialEq)]
pub struct PictureFrame {
    /// 絵の上端が、見えている段の何番目に当たるか。上に隠れていれば負。
    pub row: i64,
    /// 本文の左端から。
    pub x: f32,
    pub width: f32,
    pub height: f32,
    pub picture: Arc<Picture>,
}

/// 見えているコードのかたまり。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeFrame {
    /// 見えている段の番号。
    pub rows: Range<usize>,
    /// 写すとき。
    pub action: Action,
    /// 写したばかり。
    pub is_copied: bool,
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
    pub shape: CursorShape,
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

/// いちばん下の行。
#[derive(Clone, Debug, PartialEq)]
pub enum Bottom {
    Echo(String),
    Prompt {
        label: String,
        /// 打ち込んでいる内容。
        input: Box<Row>,
        /// `input` の中のカーソル。
        cursor: usize,
        shape: CursorShape,
        notice: Option<String>,
        popup: Box<Popup>,
    },
}

/// 縦に並べる候補。見せる分だけを持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Popup {
    pub items: Vec<String>,
    /// `items` と同じ並びの、説明と、右端に寄せる文字。説明の無い候補では空。
    pub notes: Vec<[String; 2]>,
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
        Self { items, notes: Vec::new(), selected: selected.map(|s| s - page), total }
    }
}

/// ペインに出す印。
#[derive(Default)]
struct Marks<'a> {
    /// 色を付ける行。
    current_line: Option<(usize, Face)>,
    lines: Option<&'a LineMarks>,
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
        Frame {
            tabs: self.tab_bar(),
            windows,
            borders,
            bottom: self.bottom(measure),
            bottom_rect: self.bottom_rect(),
            margin: self.margin(measure),
        }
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
            let (last, _) = rows.walk(&first, (rows.screen.rows + rows.screen.edge).ceil() as i64);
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

    /// 端と文字の間に空ける幅。
    fn margin(&self, measure: &dyn TextMeasure) -> f32 {
        measure.advance("0") * TEXT_MARGIN
    }

    /// 本文の右の余白。スクロールバーが出たり消えたりしても折り返しが変わらないよう、いつも空ける。
    pub(crate) fn right_margin(&self, measure: &dyn TextMeasure) -> f32 {
        measure.advance("0") * RIGHT_MARGIN
    }

    /// 本文の左の余白。行番号を出すなら、桁の増減で揺れないよう最低 3 桁分を取り、その両側に余白を置く。
    pub(crate) fn gutter(&self, buffer: &Buffer, view: &View, measure: &dyn TextMeasure) -> f32 {
        let margin = self.margin(measure) + self.signs(view, measure);
        if !self.has_numbers(buffer) {
            return margin;
        }
        let digits = buffer.text().line_count().ilog10() + 1;
        measure.advance("0") * digits.max(3) as f32 + self.margin(measure) + margin
    }

    /// 行番号を出すか。書式のある文書の行は、元のファイルの行と違う。
    fn has_numbers(&self, buffer: &Buffer) -> bool {
        self.settings().line_numbers && buffer.kind != BufferKind::Panel && buffer.form().is_none()
    }

    /// 行の印に使う幅。
    fn signs(&self, view: &View, measure: &dyn TextMeasure) -> f32 {
        if view.line_marks.is_some() { measure.advance("0") * SIGN_COLUMNS } else { 0. }
    }

    /// 問いの後の、入力欄の左端と幅。
    pub(crate) fn field(&self, measure: &dyn TextMeasure) -> (f32, f32) {
        let label = self.mode.prompt().map_or(0., |mb| measure.width(&mb.label));
        let (all, margin) = (self.bottom_rect(), self.margin(measure));
        let x = all.x + margin + label;
        (x, (all.width - margin - x).max(1.))
    }

    fn window_frame(&self, id: WindowId, rect: Rect, measure: &dyn TextMeasure) -> Option<WindowFrame> {
        let view = self.windows.view(id)?;
        let buffer = &self.buffers[view.buffer];
        let is_active = id == self.windows.focus();
        let place = Place::Window(id);
        let visual = Rows::new(buffer.text(), self.layout(place, measure));
        let marks = self.marks(view, is_active);
        let (rows, places, cursor) = self.visible_rows(&visual, view, &marks, self.cursor_shape(place));
        let labels = self.labels(id, &visual, &places);
        Some(WindowFrame {
            id,
            buffer: view.buffer,
            is_active,
            is_panel: buffer.kind == BufferKind::Panel,
            rect,
            body: self.body(id),
            fonts: buffer.fonts.clone(),
            line_count: buffer.text().line_count(),
            edge: self.edge(),
            right: self.right_margin(measure),
            gutter: visual.screen.gutter,
            signs: self.signs(view, measure),
            rows,
            hidden: view.top.hidden as f32,
            is_wrapped: visual.is_wrapping(),
            cursor,
            codes: self.codes(view.buffer, &places),
            pictures: pictures(&visual, &places),
            labels,
            mode_line: self.mode_line(id, buffer, view, &visual),
            scroll: display::scroll_state(&visual, view),
        })
    }

    /// 見えているコードのかたまり。
    fn codes(&self, id: BufferId, places: &[(VisualRow, Shown)]) -> Vec<CodeFrame> {
        let Some(form) = self.buffers[id].form() else { return Vec::new() };
        let code_of = |(row, _): &(VisualRow, Shown)| match form.looks.get(row.line())?.kind {
            LineKind::Code(code) if row.is_text() => Some(code),
            _ => None,
        };
        let mut start = 0;
        let runs = places.chunk_by(|a, b| code_of(a) == code_of(b)).filter_map(|run| {
            let rows = start..start + run.len();
            start = rows.end;
            let code = code_of(&run[0])?;
            Some(CodeFrame { rows, action: Action::CopyCode(code), is_copied: self.is_copied(id, code) })
        });
        runs.collect()
    }

    /// 見えている段の中にある、飛び先のラベル。
    fn labels(&self, window: WindowId, visual: &Rows<'_>, shown: &[(VisualRow, Shown)]) -> Vec<Label> {
        let Mode::Jump(jump) = &self.mode else { return Vec::new() };
        let places = jump.remaining().filter(|(_, place)| place.window == window);
        let labels = places.filter_map(|(label, place)| {
            let at = visual.row_at(place.at.at());
            let row = shown.binary_search_by_key(&at.key, |(row, _)| row.key).ok()?;
            let (at, shown) = &shown[row];
            let byte = visual.caret_in(at, shown, place.at.at());
            (byte < visual.slice(at, shown).len()).then(|| Label { row, byte, text: label.to_owned() })
        });
        labels.collect()
    }

    /// 変換中の所では文字の間を指す。変換中の文字にかぶせると、読めなくなる。入力欄は上書きしない。
    fn cursor_shape(&self, place: Place) -> CursorShape {
        let shape = self.settings().cursor_shape;
        match place {
            _ if place == self.input_place() && !self.keyboard.preedit.text.is_empty() => CursorShape::Bar,
            Place::Window(_) if self.keyboard.overwrite => shape.for_overwrite(),
            _ => shape,
        }
    }

    /// 見えている段と、その中のカーソル。
    fn visible_rows(
        &self,
        visual: &Rows<'_>,
        view: &View,
        marks: &Marks<'_>,
        shape: CursorShape,
    ) -> (Vec<Row>, Vec<(VisualRow, Shown)>, Option<Cursor>) {
        // 下の余白にも、続きの段がのぞく
        let count = (view.top.hidden + f64::from(visual.screen.rows + visual.screen.edge)).ceil() as usize;
        let at_cursor = visual.row_at(view.cursor);
        let mut rows = Vec::with_capacity(count);
        let mut places = Vec::with_capacity(count);
        let mut cursor = None;
        let mut next = Some(visual.top(&view.top));
        while let Some(at) = next.take_if(|_| rows.len() < count) {
            next = visual.next(&at);
            let shown = visual.shown(&at, view.cursor);
            let mut row = self.row(visual, &at, &shown, &self.buffers[view.buffer], marks);
            row.tail = self.tail(view.buffer, &at);
            if at == at_cursor {
                row.scroll_x = view.scroll_x;
                let byte = visual.caret_in(&at, &shown, view.cursor);
                cursor = Some(Cursor { row: rows.len(), byte, shape });
            }
            rows.push(row);
            places.push((at, shown));
        }
        (rows, places, cursor)
    }

    fn tail(&self, id: BufferId, at: &VisualRow) -> Option<(String, Face)> {
        let listing = self.buffers[id].listing.as_ref().filter(|_| at.is_first())?;
        listing.item(listing.at_line(at.line())?)?.1.tail().cloned()
    }

    /// 段の中身。
    fn row(
        &self,
        visual: &Rows<'_>,
        at: &VisualRow,
        shown: &Shown,
        buffer: &Buffer,
        marks: &Marks<'_>,
    ) -> Row {
        if let Some(block) = visual.block(at) {
            let BlockRow { text, spans, tint } = block.clone();
            return Row { line: at.line(), text, spans, tint, is_inserted: true, ..Row::default() };
        }
        let line = visual.line(at.line());
        let mark = marks.lines.and_then(|lines| lines.at(line.start));
        let current = marks.current_line.filter(|(line, _)| *line == at.line()).map(|(_, face)| face);
        let text = visual.slice(at, shown);
        let selected = |end: usize| marks.region.as_ref().is_some_and(|r| r.contains(&end));
        let mut row = Row {
            line: at.line(),
            start: line.to_text(shown.start()) - line.start,
            arrangement: visual.arrange(at, shown, &text),
            strokes: visual.strokes(at),
            text,
            wraps: at.wraps(),
            number: (self.has_numbers(buffer) && at.is_first()).then_some(at.line() + 1),
            sign: mark.filter(|_| at.is_first()).map(|mark| mark.sign),
            tint: mark.map(|mark| mark.tint).or(current),
            region_continues: visual.close_of(at, shown).is_some_and(selected),
            ..Row::default()
        };
        let mut offset = 0;
        for piece in shown.ranges().flat_map(|range| line.pieces(range)) {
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
    fn marks<'a>(&'a self, view: &'a View, is_active: bool) -> Marks<'a> {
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
            lines: view.line_marks.as_ref(),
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
        // 段に出す文字の中の範囲
        let within = |at: &Range<usize>| {
            let (start, end) = (at.start.max(range.start), at.end.min(range.end));
            (start < end).then(|| offset + start - range.start..offset + end - range.start)
        };
        if let Some(form) = buffer.form() {
            let links = form.links_from(range.start).iter().take_while(|(at, _)| at.start < range.end);
            let spots = links.filter_map(|(at, _)| Some((within(at)?, Action::Follow(at.start))));
            row.spots.extend(spots);
        }
        let mut add = |at: Range<usize>, face: Face| {
            row.spans.extend(within(&at).map(|at| (at, face)));
        };
        // 一覧の色は中身の一部なので、色分けを切っても残す
        let is_colored =
            self.settings().font_lock || matches!(buffer.kind, BufferKind::Listing | BufferKind::Panel);
        if is_colored {
            let colors = buffer.highlights.within(range.clone());
            colors.for_each(|(at, face)| add(at.clone(), *face));
        }
        if let Some(lines) = marks.lines {
            lines.within(range.clone()).for_each(|(at, face)| add(at.clone(), *face));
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

    fn bottom(&self, measure: &dyn TextMeasure) -> Bottom {
        if let Some(mb) = self.mode.prompt() {
            let visual = Rows::new(mb.buffer.text(), self.layout(Place::Field, measure));
            let at = visual.row_at(mb.view.cursor);
            let shown = visual.shown(&at, mb.view.cursor);
            let marks = Marks { region: mb.view.region(mb.buffer.text()), ..Marks::default() };
            let mut input = self.row(&visual, &at, &shown, &mb.buffer, &marks);
            let cursor = visual.caret_in(&at, &shown, mb.view.cursor);
            // 長く打っても、カーソルはいつも見える
            let (_, width) = self.field(measure);
            let past = measure.x_at(&input.text, cursor) - width;
            input.scroll_x = if past > 0. { past + width * PROMPT_MARGIN } else { 0. };
            let mut popup = Popup::new(mb.candidates.iter().map(Candidate::label), mb.selected);
            if let Some(about) = mb.spec().about {
                popup.notes = popup.items.iter().map(|item| about(self, item)).collect();
            }
            return Bottom::Prompt {
                label: mb.label.clone(),
                input: Box::new(input),
                cursor,
                shape: self.cursor_shape(Place::Field),
                notice: mb.notice.clone(),
                popup: Box::new(popup),
            };
        }
        if let Some(message) = &self.notes.echo {
            return Bottom::Echo(message.clone());
        }
        if let Some(search) = self.mode.search() {
            let error = search.error.as_ref().map(|e| format!("  [{e}]")).unwrap_or_default();
            return Bottom::Echo(format!("{}{}{error}", search.label(), search.query));
        }
        let hint = self.windows.focused_dock().and_then(|_| self.item_here()?.hint());
        Bottom::Echo(hint.unwrap_or(self.mode.hint()).to_owned())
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

fn pictures(visual: &Rows<'_>, places: &[(VisualRow, Shown)]) -> Vec<PictureFrame> {
    let shown = visual.pictures.iter().filter_map(|p| {
        let row = places.iter().position(|(row, _)| row.line() == p.line)?;
        let within = match places[row].0.key.part {
            Part::Below(n) => n as i64 + 1,
            Part::Above(_) | Part::Text(_) => 0,
        };
        let (x, width, height) = (p.x, p.width, p.height);
        Some(PictureFrame { row: row as i64 - within, x, width, height, picture: p.picture.clone() })
    });
    shown.collect()
}
