//! `Frame` のどこがウィンドウのどこにあるか。描く側とマウスの側が同じ式を使う。

use std::borrow::Cow;
use std::ops::Range;

use constants::ui::{
    BAR_LINE_HEIGHT, BORDER, BORDER_GRIP, CURSOR_WIDTH, FIELD_LINE_HEIGHT, LIST_THUMB_WIDTH,
    MIN_THUMB_HEIGHT, MODE_LINE_MARGIN, PADDING, TAB_MARGIN, TAB_MARK_WIDTH, TAB_TITLE_WIDTH, THUMB_INSET,
};
use editor::{
    Action, Arrangement, Axis, Border, Bottom, BufferId, CUT, CodeFrame, Cursor, CursorShape, Frame, Measure,
    PictureFrame, Rect, Row, Segment, TabBar, TextMeasure, Tone, Typeface, WindowFrame, WindowId,
    drop_segments, fit, grapheme_end, tail_room,
};

use crate::layout::follow::Place;

/// ウィンドウの中のペインの配置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub width: f32,
    pub height: f32,
    /// タブの並びを左へずらす幅。
    pub tab_scroll: f32,
}

/// ポインタの下にあるもの。
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Border(Border),
    Tab(BufferId),
    /// タブを閉じる印。
    CloseTab(BufferId),
    /// 見えていないタブがある印と、押したときに並びを送る幅。
    MoreTabs(f32),
    /// ミニバッファの候補。番号は、全体の中のもの。
    Candidate(usize),
    Press {
        window: WindowId,
        action: Action,
    },
    Text(WindowId),
    /// ミニバッファの入力欄。
    Field,
    /// つまみと、つかんだ所からつまみの上端までの距離。
    Thumb {
        window: WindowId,
        grab: f32,
    },
}

impl Hit {
    /// 押すと何かが起きる所か。見ただけで分かるように、ポインタの形を変える。
    pub fn is_pressable(&self) -> bool {
        matches!(
            self,
            Self::Tab(_) | Self::CloseTab(_) | Self::MoreTabs(_) | Self::Candidate(_) | Self::Press { .. }
        )
    }
}

/// ポインタの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    /// 打つことも押すこともできない所の矢印。後ろにあるものの形を透かさない。
    Plain,
    Text,
    /// 左右に引く境目。
    Row,
    /// 上下に引く境目。
    Column,
    /// 押せる所。
    Button,
}

/// 打った文字が入る段と、その左上。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaretRow<'a> {
    pub text: &'a str,
    pub arrangement: &'a Arrangement,
    /// 段の中のカーソルの位置。
    pub byte: usize,
    pub x: f32,
    /// カーソルを、ここより右に出さない。横に送れるなら無い。
    pub limit: Option<f32>,
    pub y: f32,
    pub height: f32,
    pub typeface: Typeface<'a>,
    pub shape: CursorShape,
}

/// カーソルと、そのまわり。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaretPlace {
    pub place: Place,
    pub rect: Rect,
    pub shape: CursorShape,
    /// カーソルが見えてよい範囲。
    pub clip: Rect,
    /// 演出が動いてよい範囲。
    pub pane: Rect,
}

/// タブ 1 つの置き場所。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabPlace {
    pub all: Rect,
    /// 題を出せる範囲。
    pub title: Rect,
    /// 閉じる印。
    pub close: Rect,
}

pub(crate) fn contains(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
}

/// 写すボタンの文字。
pub fn copy_label(code: &CodeFrame) -> &'static str {
    if code.is_copied { "Copied" } else { "Copy" }
}

/// ペインの本文に描くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Piece {
    Rows,
    Pictures,
    CopyButtons,
    Cursor,
    Labels,
    Thumb,
}

impl Piece {
    /// 描く順。gpui では、重なったものは後に描いたほど手前に出る。押す所は、手前から調べる。
    pub const ORDER: [Self; 6] =
        [Self::Rows, Self::Pictures, Self::CopyButtons, Self::Cursor, Self::Labels, Self::Thumb];
}

/// 1 行の文字を、帯の縦の真ん中に置いたときの上端。
pub fn text_y(band: Rect, line_height: f32) -> f32 {
    band.y + ((band.height - line_height) / 2.).round()
}

impl Geometry {
    /// タブの置き場所。帯からはみ出すものも含む。
    pub fn tabs(&self, bar: &TabBar, measure: &dyn TextMeasure) -> Vec<TabPlace> {
        let measure = &*Measure::new(measure, Typeface::Bars);
        let mut x = bar.rect.x - self.tab_scroll;
        let place = |tab: &editor::Tab| {
            let (least, most) = TAB_TITLE_WIDTH;
            let width = measure.width(&tab.title).clamp(least, most);
            let title = Rect { x: x + TAB_MARGIN, width, ..bar.rect };
            let close = Rect { x: title.x + width + PADDING, width: BAR_LINE_HEIGHT, ..bar.rect };
            let all = Rect { x, width: close.x + close.width + PADDING - x, ..bar.rect };
            x += all.width;
            TabPlace { all, title, close }
        };
        bar.tabs.iter().map(place).collect()
    }

    /// 並びをはみ出さない範囲に収めたずらし。`reveal` なら、見ているタブも入るようにする。
    pub fn tab_scroll(&self, bar: &TabBar, measure: &dyn TextMeasure, reveal: bool) -> f32 {
        let places = Self { tab_scroll: 0., ..*self }.tabs(bar, measure);
        let left = |r: Rect| r.x - bar.rect.x;
        let end = places.last().map_or(0., |p| left(p.all) + p.all.width);
        let mut scroll = self.tab_scroll;
        if let Some((_, p)) = bar.tabs.iter().zip(&places).find(|(t, _)| reveal && t.is_shown) {
            // 端の印の下に隠れない所まで
            scroll = scroll.max(left(p.all) + p.all.width + TAB_MARK_WIDTH - bar.rect.width);
            scroll = scroll.min(left(p.all) - TAB_MARK_WIDTH);
        }
        scroll.min(end - bar.rect.width).max(0.)
    }

    /// 見えていないタブがある印。左と右。
    pub fn more_tabs(&self, bar: &TabBar, places: &[TabPlace]) -> [Option<Rect>; 2] {
        let mark = Rect { width: TAB_MARK_WIDTH.min(bar.rect.width / 2.), ..bar.rect };
        let end = bar.rect.x + bar.rect.width;
        // 端数の誤差で、印だけが残らないようにする
        let is_over = places.last().is_some_and(|p| p.all.x + p.all.width > end + 0.5);
        [(self.tab_scroll > 0.5).then_some(mark), is_over.then_some(Rect { x: end - mark.width, ..mark })]
    }

    /// つかんだタブを `x` で離したときの番号。ほかのタブの真ん中を越えたら入れ替わる。
    pub fn tab_drop(&self, bar: &TabBar, measure: &dyn TextMeasure, buffer: BufferId, x: f32) -> usize {
        let others = bar.tabs.iter().zip(self.tabs(bar, measure)).filter(|(t, _)| t.buffer != buffer);
        others.filter(|(_, p)| p.all.x + p.all.width / 2. < x).count()
    }

    /// モードラインの文字と、その置き場所と、前のものとの間の幅。入りきらなければ、無くても困らないものから省く。
    pub fn mode_line(&self, w: &WindowFrame, measure: &dyn TextMeasure) -> Vec<(Segment, Rect, f32)> {
        let measure = &*Measure::new(measure, Typeface::Bars);
        let line = self.mode_line_rect(w);
        let widths = |side: &[Segment]| -> Vec<[f32; 2]> {
            let joint = |i: usize, s: &Segment| if i == 0 { 0. } else { measure.width(s.joint) };
            // 絵は、字の高さと同じくらいの、真四角に描く
            let own = |s: &Segment| match (s.icon, s.tone) {
                (Some(_), _) => measure.width("00"),
                (None, Tone::Strong) => measure.strong_width(&s.text),
                _ => measure.width(&s.text),
            };
            side.iter().enumerate().map(|(i, s)| [joint(i, s), own(s)]).collect()
        };
        let all = |side: &[Segment]| widths(side).iter().flatten().sum::<f32>();
        let mut sides = w.mode_line.segments();
        // 左と右がつながって見えない幅を空ける
        let gap = measure.width("  ");
        while sides.iter().map(|side| all(side)).sum::<f32>() + gap > line.width - MODE_LINE_MARGIN * 2.
            && let Some(rank) = sides.iter().flatten().map(|s| s.rank).max().filter(|r| *r > 0)
        {
            sides.iter_mut().for_each(|side| drop_segments(side, rank));
        }
        let [left, right] = sides;
        let mut placed = Vec::new();
        let mut put = |mut x: f32, side: Vec<Segment>| {
            for ([joint, width], segment) in widths(&side).into_iter().zip(side) {
                x += joint;
                placed.push((segment, Rect { x, width, ..line }, joint));
                x += width;
            }
        };
        let end = line.x + MODE_LINE_MARGIN + all(&left);
        put(line.x + MODE_LINE_MARGIN, left);
        // 省けるものを省いても入らなければ、右のものは左のものの後に続けて、端で切れる
        put((line.x + line.width - MODE_LINE_MARGIN - all(&right)).max(end), right);
        placed
    }

    /// ペインのうち、本文でない所。
    pub fn mode_line_rect(&self, w: &WindowFrame) -> Rect {
        let y = if w.body.y > w.rect.y { w.rect.y } else { w.body.y + w.body.height };
        Rect { y, height: w.rect.height - w.body.height, ..w.rect }
    }

    /// ポインタの形が変わる所。後のものほど手前。
    ///
    /// 押せる所は文字の並びで決まるので、並べない。今そこにいるか (`is_on_button`) だけを受け取り、いれば全体を手の形にする。
    pub fn pointers(
        &self,
        frame: &Frame,
        measure: &dyn TextMeasure,
        is_on_button: bool,
    ) -> Vec<(Rect, Pointer)> {
        let text = frame.windows.iter().filter(|w| !w.is_list).map(|w| {
            let body = w.body;
            (Rect { width: (body.width - w.right).max(0.), ..body }, Pointer::Text)
        });
        let borders = frame
            .borders
            .iter()
            .map(|b| (self.grip(b), if b.axis == Axis::Row { Pointer::Row } else { Pointer::Column }));
        let whole = Rect { x: 0., y: 0., width: self.width, height: self.height };
        let choices = self.choices(frame).map(|(place, _)| (place.rect, Pointer::Plain));
        let field = self.entry(frame, measure).map(|rect| (rect, Pointer::Text));
        let button = is_on_button.then_some((whole, Pointer::Button));
        text.chain(borders).chain(choices).chain(field).chain(button).collect()
    }

    /// 境目をつかめる範囲。
    pub fn grip(&self, border: &Border) -> Rect {
        let r = border.rect;
        match border.axis {
            Axis::Row => Rect { x: r.x - BORDER_GRIP, width: BORDER_GRIP * 2., ..r },
            Axis::Column => Rect { y: r.y - BORDER_GRIP, height: BORDER_GRIP * 2., ..r },
        }
    }

    /// 段の文字の左端。横に送った分だけ、左へはみ出す。
    pub fn row_x(&self, w: &WindowFrame, row: &Row) -> f32 {
        w.rect.x + w.gutter - row.scroll_x
    }

    pub fn row_y(&self, w: &WindowFrame, row: usize) -> f32 {
        w.body.y + w.edge + (row as f32 - w.hidden) * w.line_height
    }

    /// スクロールバーのつまみ。1 画面に収まるなら無い。
    pub fn thumb(&self, w: &WindowFrame) -> Option<Rect> {
        let (size, progress) = w.scroll?;
        let body = w.body;
        let height = (body.height * size as f32).max(MIN_THUMB_HEIGHT).min(body.height);
        Some(Rect {
            x: body.x + body.width - w.right,
            y: body.y + (body.height - height) * progress as f32,
            width: w.right,
            height,
        })
    }

    /// つまみのうち、色を塗る所。押せる所より細くする。
    pub fn drawn_thumb(&self, w: &WindowFrame) -> Option<Rect> {
        let thumb = self.thumb(w)?;
        if w.is_list {
            // 選んだ行の地に掛からない太さにする。つかめる幅は変えない
            let x = thumb.x + thumb.width - LIST_THUMB_WIDTH - BORDER;
            return Some(Rect { x: x.max(thumb.x), width: LIST_THUMB_WIDTH.min(thumb.width), ..thumb });
        }
        // 余白が狭くても、半分は残す
        let inset = THUMB_INSET.min(thumb.width / 4.);
        Some(Rect { x: thumb.x + inset, width: thumb.width - inset * 2., ..thumb })
    }

    /// つまみを動かした先の進み具合。
    pub fn progress(&self, w: &WindowFrame, y: f32, grab: f32) -> f64 {
        let (body, thumb) = (w.body, self.thumb(w).map_or(0., |t| t.height));
        let room = (body.height - thumb).max(1.);
        f64::from((y - grab - body.y) / room).clamp(0., 1.)
    }

    pub fn hit(&self, frame: &Frame, measure: &dyn TextMeasure, x: f32, y: f32) -> Option<Hit> {
        let inside = |r: Rect| contains(r, x, y);
        if let Some(choice) = self.choice_at(frame, x, y) {
            return choice.map(Hit::Candidate);
        }
        if question(frame).is_some_and(inside) {
            return Some(Hit::Field);
        }
        if let Some(border) = frame.borders.iter().find(|b| inside(self.grip(b))) {
            return Some(Hit::Border(border.clone()));
        }
        if let Some(bar) = frame.tabs.as_ref().filter(|bar| inside(bar.rect)) {
            let places = self.tabs(bar, measure);
            let marks = self.more_tabs(bar, &places);
            if let Some(n) = marks.iter().position(|mark| mark.is_some_and(inside)) {
                return Some(Hit::MoreTabs(bar.rect.width / 2. * [-1., 1.][n]));
            }
            let (tab, place) = bar.tabs.iter().zip(places).find(|(_, p)| inside(p.all))?;
            let is_close = inside(place.close);
            return Some(if is_close { Hit::CloseTab(tab.buffer) } else { Hit::Tab(tab.buffer) });
        }
        let w = frame.windows.iter().find(|w| inside(w.rect))?;
        if !inside(w.body) {
            let pressed = self.mode_line(w, measure);
            let pressed = pressed.into_iter().find(|(_, r, _)| inside(*r));
            let action = pressed.and_then(|(segment, ..)| segment.action)?;
            return Some(Hit::Press { window: w.id, action });
        }
        if let Some(thumb) = self.thumb(w).filter(|t| x >= t.x) {
            // つまみの外を押したら、つまみの真ん中をそこへ持ってくる
            let grab = if inside(thumb) { y - thumb.y } else { thumb.height / 2. };
            return Some(Hit::Thumb { window: w.id, grab });
        }
        if let Some(code) = w.codes.iter().find(|code| inside(self.copy_button(w, code, measure))) {
            return Some(Hit::Press { window: w.id, action: code.action.clone() });
        }
        if let Some(line) = self.cut(w, frame.margin, measure, x, y) {
            return Some(Hit::Press { window: w.id, action: Action::Expand(line) });
        }
        if let Some(action) = self.spot(w, frame.margin, measure, x, y) {
            return Some(Hit::Press { window: w.id, action });
        }
        Some(Hit::Text(w.id))
    }

    /// 点に、切れた印のある段の行。
    fn cut(&self, w: &WindowFrame, margin: f32, measure: &dyn TextMeasure, x: f32, y: f32) -> Option<usize> {
        let row = self.row_under(w, y).filter(|row| !row.is_inserted)?;
        let mut marks = cut_marks(w, self.row_clip(w, row, margin, measure), measure);
        marks.any(|mark| mark.contains(&x)).then_some(row.line)
    }

    /// 高さ `y` の、見えている段の番号。段があるとは限らない。
    pub(crate) fn row_at(&self, w: &WindowFrame, y: f32) -> Option<usize> {
        let row = ((y - w.body.y - w.edge) / w.line_height + w.hidden).floor();
        (row >= 0.).then_some(row as usize)
    }

    fn row_under<'f>(&self, w: &'f WindowFrame, y: f32) -> Option<&'f Row> {
        w.rows.get(self.row_at(w, y)?)
    }

    /// 点にある、押せる文字。見えていない所は押せない。
    fn spot(
        &self,
        w: &WindowFrame,
        margin: f32,
        measure: &dyn TextMeasure,
        x: f32,
        y: f32,
    ) -> Option<Action> {
        let row = self.row_under(w, y).filter(|row| !row.spots.is_empty())?;
        contains(self.row_clip(w, row, margin, measure).0, x, y).then_some(())?;
        let measure = &*Measure::new(measure, w.typeface());
        let x = x - self.row_x(w, row);
        let found = row.spots.iter().find(|(at, _)| {
            let (left, right) = row.arrangement.span(&row.text, at.clone(), measure);
            (left..right).contains(&x)
        });
        found.map(|(_, action)| action.clone())
    }

    /// 点に本文の見えているペイン。候補の一覧や境目が手前にあれば、無い。
    pub(crate) fn body_at<'f>(&self, frame: &'f Frame, x: f32, y: f32) -> Option<&'f WindowFrame> {
        let inside = |r: Rect| contains(r, x, y);
        let is_covered =
            self.choice_at(frame, x, y).is_some() || frame.borders.iter().any(|b| inside(self.grip(b)));
        frame.windows.iter().find(|w| inside(w.body)).filter(|_| !is_covered)
    }

    /// 点のあるコードのかたまりの番号。
    pub fn code_at(&self, w: &WindowFrame, x: f32, y: f32) -> Option<usize> {
        contains(w.body, x, y).then_some(())?;
        let top = |row: usize| self.row_y(w, row);
        w.codes.iter().position(|code| (top(code.rows.start)..top(code.rows.end)).contains(&y))
    }

    /// 絵の場所。上の端は、隠れていることもある。
    pub fn picture(&self, w: &WindowFrame, picture: &PictureFrame) -> Rect {
        let y = self.row_y(w, 0) + picture.row as f32 * w.line_height;
        Rect { x: w.rect.x + w.gutter + picture.x, y, width: picture.width, height: picture.height }
    }

    /// 写すボタン。かたまりの見えている所の、右上に置く。かたまりからは、下にも左にもはみ出さない。
    pub fn copy_button(&self, w: &WindowFrame, code: &CodeFrame, measure: &dyn TextMeasure) -> Rect {
        let measure = &*Measure::new(measure, w.typeface());
        let strokes = w.rows.get(code.rows.start).into_iter().flat_map(|row| &row.strokes);
        let ground = strokes.map(|s| s.x + s.width).fold(0., f32::max);
        let left = w.rect.x + w.gutter;
        let right = (left + ground).min(w.body.x + w.body.width - w.right).max(left);
        let width = (measure.width(copy_label(code)) + PADDING * 2.).min(right - left);
        let last = self.row_y(w, code.rows.end) - w.line_height;
        let y = self.row_y(w, code.rows.start).max(w.body.y).min(last);
        Rect { x: right - width, y, width, height: w.line_height }
    }

    /// 段の中のカーソルのある所。縦線でなければ、カーソルの後ろの 1 文字の広さ。
    pub fn cursor(&self, row: &CaretRow<'_>, measure: &dyn TextMeasure) -> Rect {
        let CaretRow { text, arrangement, byte, x, limit, y, height, typeface, shape } = *row;
        let measure = &*Measure::new(measure, typeface);
        let (left, width) = match shape {
            CursorShape::Bar => (arrangement.x_at(text, byte, measure), CURSOR_WIDTH),
            // 行の終わりには文字が無い
            _ if byte >= text.len() => (arrangement.x_at(text, byte, measure), measure.advance("0")),
            _ => {
                let (left, right) = arrangement.span(text, byte..grapheme_end(text, byte), measure);
                // 幅の無い文字の上でも見えるようにする
                (left, if right > left { right - left } else { CURSOR_WIDTH })
            }
        };
        // 折り返した段の終わりの空白は、右へはみ出す。カーソルは端に止める
        let left = limit.map_or(x + left, |limit| (x + left).min(limit - width).max(x));
        Rect { x: left, y, width, height }
    }

    /// ペインの中の、カーソルのある段。
    pub fn cursor_row<'f>(&self, w: &'f WindowFrame) -> Option<CaretRow<'f>> {
        let Cursor { row: at, byte, shape } = w.cursor?;
        let row = w.rows.get(at)?;
        Some(CaretRow {
            text: &row.text,
            arrangement: &row.arrangement,
            byte,
            x: self.row_x(w, row),
            limit: w.is_wrapped.then_some(w.body.x + w.body.width - w.right),
            y: self.row_y(w, at),
            height: w.line_height,
            typeface: w.typeface(),
            shape,
        })
    }

    /// 段の文字を見せる範囲と、左と右で切れているか。横に送った段は、行番号の上に出ない。
    ///
    /// 切れる側は、印を置く分を空け、文字の途中では切らない。
    pub fn row_clip(
        &self,
        w: &WindowFrame,
        row: &Row,
        margin: f32,
        measure: &dyn TextMeasure,
    ) -> (Rect, [bool; 2]) {
        let measure = &*Measure::new(measure, w.typeface());
        let end = w.body.x + w.body.width;
        let limit = self.tail(w, row, measure).map_or(end - w.right, |(x, _)| x - margin);
        let start = w.rect.x + w.gutter;
        let origin = self.row_x(w, row);
        // 折り返した段の終わりの空白は、はみ出していてよい
        let is_cut = !w.is_wrapped && {
            // タブのほかは、どの文字も行の高さより広くないので、短い段は測らずに済む
            (row.text.contains('\t') || origin + row.text.len() as f32 * w.line_height > limit)
                && origin + row.arrangement.width(&row.text, measure) > limit
        };
        let mark = measure.advance(CUT);
        // `x` にある文字の左端と右端
        let span_at = |x: f32| {
            let at = row.arrangement.byte_at(&row.text, x - origin, measure);
            let (left, right) = row.arrangement.span(&row.text, at..grapheme_end(&row.text, at), measure);
            (origin + left, origin + right)
        };
        let is_scrolled = row.scroll_x > 0.;
        let left = if is_scrolled { span_at(start + mark).1 } else { w.rect.x };
        let right = match (is_cut, row.tail.is_some()) {
            (true, _) => span_at(limit - mark).0,
            (false, true) => limit,
            (false, false) => end,
        };
        (Rect { x: left, width: (right - left).max(0.), ..w.body }, [is_scrolled, is_cut])
    }

    /// 右の端に寄せて出す文字と、その左端。段の半分に入らなければ、切って印を付ける。
    pub fn tail<'r>(
        &self,
        w: &WindowFrame,
        row: &'r Row,
        measure: &dyn TextMeasure,
    ) -> Option<(f32, Cow<'r, str>)> {
        let (tail, _) = row.tail.as_ref()?;
        let measure = &*Measure::new(measure, w.typeface());
        let right = w.body.x + w.body.width - w.right;
        let shown = fit(tail, tail_room(w.body, w.right), measure);
        Some((right - measure.width(&shown), shown))
    }

    /// 打った文字が入る所のカーソル。
    pub fn caret(&self, frame: &Frame, measure: &dyn TextMeasure) -> Option<CaretPlace> {
        let row = self.caret_row(frame, measure)?;
        if matches!(frame.bottom, Bottom::Prompt { .. }) {
            let line = frame.bottom_rect;
            let rect = self.cursor(&row, measure);
            let clip = self.entry(frame, measure)?;
            return Some(CaretPlace { place: Place::Prompt, rect, shape: row.shape, clip, pane: line });
        }
        let w = frame.windows.iter().find(|w| w.is_active)?;
        Some(CaretPlace {
            place: Place::Pane(w.id, w.buffer),
            rect: self.cursor(&row, measure),
            shape: row.shape,
            clip: self.row_clip(w, w.rows.get(w.cursor?.row)?, frame.margin, measure).0,
            pane: w.body,
        })
    }

    /// 打った文字が入る段。
    pub fn caret_row<'f>(&self, frame: &'f Frame, measure: &dyn TextMeasure) -> Option<CaretRow<'f>> {
        if let Bottom::Prompt { label, input, cursor, shape, .. } = &frame.bottom {
            let measure = &*Measure::new(measure, Typeface::Field);
            let x = frame.bottom_rect.x + frame.bottom_margin + measure.width(label) - input.scroll_x;
            return Some(CaretRow {
                text: &input.text,
                arrangement: &input.arrangement,
                byte: *cursor,
                x,
                limit: None,
                y: text_y(frame.bottom_rect, FIELD_LINE_HEIGHT),
                height: FIELD_LINE_HEIGHT,
                typeface: Typeface::Field,
                shape: *shape,
            });
        }
        self.cursor_row(frame.windows.iter().find(|w| w.is_active)?)
    }
}

/// 問いと入力欄の行。尋ねていなければ、無い。どこを押しても、入力欄を押したことになる。
fn question(frame: &Frame) -> Option<Rect> {
    matches!(frame.bottom, Bottom::Prompt { .. }).then_some(frame.bottom_rect)
}

/// 切れた印を出す横の範囲。`clip` は `row_clip` の答え。
pub fn cut_marks(
    w: &WindowFrame,
    (text, cuts): (Rect, [bool; 2]),
    measure: &dyn TextMeasure,
) -> impl Iterator<Item = Range<f32>> + use<> {
    let mark = Measure::new(measure, w.typeface()).advance(CUT);
    let lefts = [text.x - mark, text.x + text.width];
    cuts.into_iter().zip(lefts).filter(|(is_cut, _)| *is_cut).map(move |(_, left)| left..left + mark)
}
