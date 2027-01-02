//! 表示する内容。画面の作り方 (gpui かどうか) も実際の色も知らない。

mod item;
mod row;

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use constants::display::{
    CANDIDATE_ROWS, LEAST_CANDIDATE_ROWS, LEAST_FIELD, PREVIEWED_ROWS, PROMPT_MARGIN, RIGHT_MARGIN,
    SIGN_COLUMNS,
};
use document::{LineKind, Picture};
use settings::CursorShape;
use style::Face;

pub use self::item::RowItem;
use self::row::Marks;
use crate::command::Candidate;
use crate::display::arrange::Arrangement;
use crate::display::fold::{fit_question, folded};
use crate::display::form::Stroke;
use crate::display::mode_line::{ModeLine, Notice};
use crate::display::place::Place;
use crate::display::{self, Rows, Shown, VisualRow};
use crate::editor::Editor;
use crate::event::{Action, Preedit};
use crate::input::mode::Mode;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::listing::{Item, Listing};
use crate::model::marks::blocks::Part;
use crate::model::view::View;
use crate::outside::host::{Measure, TextMeasure, Typeface};
use crate::window::layout::{Rect, WindowId};
use crate::window::windows::Border;

/// 打った文字と、その後ろの知らせの間。
pub const NOTICE_GAP: &str = "  ";

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// 開いているファイルのタブ。出さない設定なら `None`。
    pub tabs: Option<TabBar>,
    pub windows: Vec<WindowFrame>,
    pub borders: Vec<Border>,
    pub bottom: Bottom,
    /// 見えていない所で起きていること。どのペインを選んでいても同じ。
    pub notice: Option<Notice>,
    /// いちばん下の行のある所。
    pub bottom_rect: Rect,
    /// 本文の左の余白。
    pub margin: f32,
    /// いちばん下の行の、左右の余白。
    pub bottom_margin: f32,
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
    /// サイドバーの一覧。本文とは別の、決まった書体で出す。
    pub is_list: bool,
    /// 段の高さ。
    pub line_height: f32,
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

impl WindowFrame {
    /// 段を組む書体。
    pub fn typeface(&self) -> Typeface<'_> {
        if self.is_list { Typeface::List } else { Typeface::Text(&self.fonts) }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// 0 から始まる行の番号。
    pub line: usize,
    /// 行の中で、この段が始まる位置。折り返した段と長い行は、途中から始まる。足した段なら、行に足した段の中の何番目か。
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
    /// サイドバーの一覧の項目なら、その役割。
    pub item: Option<RowItem>,
    /// サイドバーの一覧の中での、0 から始まる深さ。項目でない段にもある。
    pub depth: usize,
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
        /// 右の端に出す、選んでいる候補が何番目か。候補が無ければ空。
        count: String,
    },
}

/// 縦に並べる候補。見せる分だけを持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Popup {
    pub items: Vec<String>,
    /// `items` と同じ並びの、説明と、右端に寄せる文字。説明の無い候補では空。
    pub notes: Vec<[String; 2]>,
    /// 選べる候補か。問いに添える説明なら、選べない。
    pub is_choice: bool,
    /// `items` の中で選ばれているもの。
    pub selected: Option<usize>,
    /// `items` の先頭が、全体の何番目か。
    pub first: usize,
    pub total: usize,
}

/// 一覧の右の端に寄せる文字に使ってよい幅。`right` は右の余白。
pub fn tail_room(body: Rect, right: f32) -> f32 {
    body.width / 2. - right
}

/// 入力欄の後ろに出す知らせのために、欄の右に空けておく幅。`room` は欄の幅。
pub fn notice_room(notice: &str, room: f32, measure: &dyn TextMeasure) -> f32 {
    (measure.width(NOTICE_GAP) + measure.width(notice)).min(room / 2.)
}

/// 入力欄を左へ送る幅。長く打っても、カーソルはいつも見える。
pub(crate) fn field_scroll(field: &Rows<'_>, cursor: usize) -> f32 {
    let row = field.row_at(cursor);
    let shown = field.shown(&row, cursor);
    let (text, width) = (field.slice(&row, &shown), field.screen.width);
    let past = field.measure.x_at(&text, field.caret_in(&row, &shown, cursor)) - width;
    if past > 0. { past + width * PROMPT_MARGIN } else { 0. }
}

impl Popup {
    /// 選んだものが見えるように、一度に見せる分を切り出す。
    fn new<'a>(all: impl ExactSizeIterator<Item = &'a str>, selected: Option<usize>, rows: usize) -> Self {
        let total = all.len();
        let page = selected.unwrap_or(0) / rows * rows;
        let items = all.skip(page).take(rows).map(str::to_owned).collect();
        Self {
            items,
            notes: Vec::new(),
            selected: selected.map(|s| s - page),
            first: page,
            total,
            is_choice: false,
        }
    }

    /// `rows` 段までに切り詰めたもの。選んでいるものは残る。同じ画面の中で選び直しても、並びは動かない。
    pub fn within(&self, rows: usize) -> Cow<'_, Self> {
        let rows = rows.max(1);
        if self.items.len() <= rows {
            return Cow::Borrowed(self);
        }
        let start = self.selected.unwrap_or(0) / rows * rows;
        Cow::Owned(Self {
            items: self.items.iter().skip(start).take(rows).cloned().collect(),
            notes: self.notes.iter().skip(start).take(rows).cloned().collect(),
            selected: self.selected.map(|at| at - start),
            first: self.first + start,
            ..*self
        })
    }

    /// 見せていない候補がある。
    pub fn is_paged(&self) -> bool {
        self.total > self.items.len()
    }

    /// 選んでいるのが、全体の何番目か。
    pub fn count(&self) -> String {
        let at = self.selected.map_or("-".into(), |n| (self.first + n + 1).to_string());
        format!("{at}/{}", self.total)
    }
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
            notice: self.agent_notice(),
            bottom_rect: self.bottom_rect(),
            margin: self.display.viewport.sizes.text_margin,
            bottom_margin: self.display.viewport.sizes.bottom_margin,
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
            let view = self.seen(id)?;
            let layout = self.layout_seen(id, measure)?;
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

    /// カーソルのそばに出すもの。変換エンジンの候補か、切れて見えない行の全体。
    pub fn popup(&self) -> Option<Popup> {
        let p = &self.keyboard.preedit;
        let candidates = || Popup::new(p.candidates.iter().map(String::as_str), p.selected, CANDIDATE_ROWS);
        (!p.candidates.is_empty()).then(candidates).or_else(|| self.expansion())
    }

    pub fn preedit(&self) -> &Preedit {
        &self.keyboard.preedit
    }

    /// 本文の右の余白。スクロールバーが出たり消えたりしても折り返しが変わらないよう、いつも空ける。
    pub(crate) fn right_margin(&self, measure: &dyn TextMeasure) -> f32 {
        measure.advance("0") * RIGHT_MARGIN
    }

    /// 本文の左の余白。行番号を出すなら、桁の増減で揺れないよう最低 3 桁分を取り、その両側に余白を置く。
    pub(crate) fn gutter(&self, buffer: &Buffer, view: &View, measure: &dyn TextMeasure) -> f32 {
        let sizes = self.display.viewport.sizes;
        let margin = if buffer.is_panel_list() { sizes.list_margin } else { sizes.text_margin };
        let signs = self.signs(view, measure);
        if !self.has_numbers(buffer) {
            return margin + signs;
        }
        let digits = buffer.text().line_count().ilog10() + 1;
        measure.advance("0") * digits.max(3) as f32 + margin * 2. + signs
    }

    /// 行番号を出すか。書式のある文書の行は、元のファイルの行と違う。
    fn has_numbers(&self, buffer: &Buffer) -> bool {
        self.settings().line_numbers && buffer.kind != BufferKind::Panel && buffer.form().is_none()
    }

    /// 行の印に使う幅。
    fn signs(&self, view: &View, measure: &dyn TextMeasure) -> f32 {
        if view.line_marks.is_some() { measure.advance("0") * SIGN_COLUMNS } else { 0. }
    }

    /// 入力欄の上に入る段の数。段の高さは、入力欄と同じか少し高い一覧のもので数える。
    fn rows_above_field(&self) -> usize {
        ((self.bottom_rect().y / self.display.viewport.sizes.list_line) as usize).max(1)
    }

    /// ミニバッファの候補を、1 画面に並べる数。見せるのも、送るのも、この数ずつ。
    pub(crate) fn candidate_rows(&self) -> usize {
        let rows = self.rows_above_field().min(CANDIDATE_ROWS);
        if self.mode.prompt().is_none_or(|mb| mb.spec().preview.is_none()) {
            return rows;
        }
        // 選んでいるものを本文に見せるので、本文の行も残す
        let left = PREVIEWED_ROWS * self.display.viewport.line_height;
        let room = self.bottom_rect().y - self.body(self.windows.focus()).y - left;
        rows.min(((room / self.display.viewport.sizes.list_line) as usize).max(LEAST_CANDIDATE_ROWS))
    }

    /// ミニバッファの候補の並びに隠れている、`window` の下の段の数。
    pub(crate) fn covered_rows(&self, window: WindowId) -> f32 {
        // 本文に見せるもののある問いだけ。ほかの問いを開いても、本文は動かさない
        let Some(mb) = self.mode.prompt().filter(|mb| mb.spec().preview.is_some()) else { return 0. };
        let v = self.display.viewport;
        let shown = mb.candidates.len().min(self.candidate_rows());
        let top = self.bottom_rect().y - shown as f32 * v.sizes.list_line;
        let body = self.body(window);
        ((body.y + body.height - top) / v.line_height).max(0.)
    }

    /// 問いの文。入力欄を押し出すほど長ければ、切る。
    fn prompt_label<'l>(&self, label: &'l str, measure: &Measure<'_>) -> Cow<'l, str> {
        let around = self.display.viewport.sizes.bottom_margin * 2. + measure.advance("0") * LEAST_FIELD;
        fit_question(label, self.bottom_rect().width - around - self.count_width(measure), &**measure)
    }

    /// 右の端に出す、何番目かの文字と、その前の空き。
    fn count_width(&self, measure: &Measure<'_>) -> f32 {
        let count = self.mode.prompt().map(|mb| mb.count()).unwrap_or_default();
        if count.is_empty() { 0. } else { measure.width(&count) + measure.width("  ") }
    }

    /// 問いの後の、入力欄の左端と幅。
    pub(crate) fn field(&self, measure: &dyn TextMeasure) -> (f32, f32) {
        let (all, margin) = (self.bottom_rect(), self.display.viewport.sizes.bottom_margin);
        let measure = Measure::new(measure, Typeface::Field);
        let Some(mb) = self.mode.prompt() else { return (all.x + margin, (all.width - margin * 2.).max(1.)) };
        let x = all.x + margin + measure.width(&self.prompt_label(&mb.label, &measure));
        let room = all.x + all.width - margin - self.count_width(&measure) - x;
        let notice = mb.told().map_or(0., |notice| notice_room(notice, room, &*measure));
        (x, (room - notice).max(1.))
    }

    fn window_frame(&self, id: WindowId, rect: Rect, measure: &dyn TextMeasure) -> Option<WindowFrame> {
        let view = self.seen(id)?;
        let buffer = &self.buffers[view.buffer];
        let is_active = id == self.windows.focus();
        let place = Place::Window(id);
        let visual = Rows::new(buffer.text(), self.layout_seen(id, measure)?);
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
            is_list: buffer.is_panel_list(),
            line_height: self.line_height(buffer),
            line_count: buffer.text().line_count(),
            edge: self.edge(),
            right: self.right_margin(&*visual.measure),
            gutter: visual.screen.gutter,
            signs: self.signs(view, &*visual.measure),
            rows,
            hidden: view.top.hidden as f32,
            is_wrapped: visual.is_wrapping(),
            cursor,
            codes: self.codes(view.buffer, &places),
            pictures: pictures(&visual, &places),
            labels,
            mode_line: self.mode_line(id, &self.buffers[self.windows.view(id)?.buffer], view, &visual),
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
        let Some(buffer) = self.windows.view(window).map(|view| view.buffer) else { return Vec::new() };
        let places = jump.remaining().filter(|(_, place)| (place.window, place.buffer) == (window, buffer));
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
            if let Some(listing) = self.listing_at(view.buffer, &at) {
                let item = listing.on_line(at.line());
                row.tail = item.and_then(Item::tail).cloned();
                if self.buffers[view.buffer].is_panel_list() {
                    row.item = item.map(RowItem::of);
                    row.depth = listing.depth_at(at.line());
                }
            }
            if at == at_cursor {
                row.scroll_x = if visual.is_wrapping() { 0. } else { view.scroll_x };
                let byte = visual.caret_in(&at, &shown, view.cursor);
                cursor = Some(Cursor { row: rows.len(), byte, shape });
            }
            rows.push(row);
            places.push((at, shown));
        }
        (rows, places, cursor)
    }

    /// カーソルの段の、右の端に寄せる文字と余白の幅。
    pub(crate) fn tail_width(&self, window: WindowId, measure: &dyn TextMeasure) -> f32 {
        let Some((view, layout)) = self.seen(window).zip(self.layout_seen(window, measure)) else {
            return 0.;
        };
        let visual = Rows::new(self.buffers[view.buffer].text(), layout);
        let at = visual.row_at(view.cursor);
        let item = self.listing_at(view.buffer, &at).and_then(|listing| listing.on_line(at.line()));
        let Some((tail, _)) = item.and_then(Item::tail) else { return 0. };
        let room = tail_room(self.body(window), self.right_margin(&*visual.measure));
        visual.measure.width(tail).min(room) + self.display.viewport.sizes.text_margin
    }

    /// 一覧のバッファで、段から行が始まるなら、その一覧。
    fn listing_at(&self, id: BufferId, at: &VisualRow) -> Option<&Listing> {
        self.buffers[id].listing.as_ref().filter(|_| at.is_first())
    }

    fn bottom(&self, measure: &dyn TextMeasure) -> Bottom {
        if let Some(mb) = self.mode.prompt() {
            let visual = Rows::new(mb.buffer.text(), self.layout(Place::Field, measure));
            let at = visual.row_at(mb.view.cursor);
            let shown = visual.shown(&at, mb.view.cursor);
            let marks = Marks::of_region(mb.view.region(mb.buffer.text()));
            let mut input = self.row(&visual, &at, &shown, &mb.buffer, &marks);
            let cursor = visual.caret_in(&at, &shown, mb.view.cursor);
            input.scroll_x = field_scroll(&visual, mb.view.cursor);
            let mut popup =
                Popup::new(mb.candidates.iter().map(Candidate::label), mb.selected, self.candidate_rows());
            popup.is_choice = true;
            if let Some(about) = mb.spec().about {
                let shown = mb.candidates.iter().skip(popup.first).take(popup.items.len());
                popup.notes = shown.map(|c| about(&self.asking(mb), &c.value)).collect();
            }
            if let Some(details) = mb.spec().details {
                // 答える前に読むものなので、切らずに折り返す
                let (line, sizes) = (self.bottom_rect(), self.display.viewport.sizes);
                let limit = self.rows_above_field();
                let lines = details(&self.asking(mb)).into_iter().map(Cow::from);
                let items = folded(lines, line.width - sizes.bottom_margin * 2., limit, &*visual.measure);
                popup = Popup { total: items.len(), items, ..Popup::default() };
            }
            return Bottom::Prompt {
                label: self.prompt_label(&mb.label, &Measure::new(measure, Typeface::Field)).into_owned(),
                input: Box::new(input),
                cursor,
                shape: self.cursor_shape(Place::Field),
                notice: mb.told().map(str::to_owned),
                popup: Box::new(popup),
                count: mb.count(),
            };
        }
        if let (Mode::Playback(playback), Some(message)) = (&self.mode, &self.notes.echo) {
            return Bottom::Echo(format!("{}  {message}", playback.hint));
        }
        if let Some(message) = &self.notes.echo {
            return Bottom::Echo(message.clone());
        }
        if let Some(search) = self.mode.search() {
            // かなだけで探していることは、結果を見ても分からない
            let trouble =
                self.no_candidates().filter(|_| search.is_migemo).map(|why| format!("no kanji: {why}"));
            let error = search.error.clone().or(trouble);
            let error = error.map(|e| format!(" [{e}]")).unwrap_or_default();
            return Bottom::Echo(format!("{}{}{error}", search.label(), search.query));
        }
        let hint = self.windows.focused_dock().and_then(|_| self.item_here()?.hint());
        Bottom::Echo(hint.unwrap_or(self.mode.hint()).to_owned())
    }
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
