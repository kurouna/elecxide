//! `Frame` のどこがウィンドウのどこにあるか。描く側とマウスの側が同じ式を使う。

use constants::ui::{BORDER_GRIP, CURSOR_WIDTH, MIN_THUMB_HEIGHT, PADDING, SCROLLBAR_WIDTH, TAB_TITLE_WIDTH};
use editor::{
    Action, Axis, Border, Bottom, BufferId, Cursor, Frame, Rect, Row, Segment, TabBar, TextMeasure,
    WindowFrame, WindowId,
};

use crate::layout::follow::Place;

/// ウィンドウの中のペインの配置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub width: f32,
    pub height: f32,
    pub line_height: f32,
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
    Press {
        window: WindowId,
        action: Action,
    },
    Text(WindowId),
    /// つまみと、つかんだ所からつまみの上端までの距離。
    Thumb {
        window: WindowId,
        grab: f32,
    },
}

/// 打った文字が入る段と、その左上。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaretRow<'a> {
    pub text: &'a str,
    /// 段の中のカーソルの位置。
    pub byte: usize,
    pub x: f32,
    pub y: f32,
    /// 段の書体。空なら設定に従う。
    pub fonts: &'a [String],
}

/// カーソルと、そのまわり。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaretPlace {
    pub place: Place,
    pub rect: Rect,
    /// 上書きの間は、文字にかぶせる。
    pub is_block: bool,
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

impl Geometry {
    /// タブの置き場所。帯からはみ出すものも含む。
    pub fn tabs(&self, bar: &TabBar, measure: &dyn TextMeasure) -> Vec<TabPlace> {
        let mut x = bar.rect.x - self.tab_scroll;
        let place = |tab: &editor::Tab| {
            let (least, most) = TAB_TITLE_WIDTH;
            let width = measure.x_at(&tab.title, tab.title.len()).clamp(least, most);
            let title = Rect { x: x + PADDING * 2., width, ..bar.rect };
            let close = Rect { x: title.x + width + PADDING, width: self.line_height, ..bar.rect };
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
            scroll = scroll.max(left(p.all) + p.all.width - bar.rect.width).min(left(p.all));
        }
        scroll.min(end - bar.rect.width).max(0.)
    }

    /// つかんだタブを `x` で離したときの番号。ほかのタブの真ん中を越えたら入れ替わる。
    pub fn tab_drop(&self, bar: &TabBar, measure: &dyn TextMeasure, buffer: BufferId, x: f32) -> usize {
        let others = bar.tabs.iter().zip(self.tabs(bar, measure)).filter(|(t, _)| t.buffer != buffer);
        others.filter(|(_, p)| p.all.x + p.all.width / 2. < x).count()
    }

    /// モードラインの文字と、その置き場所。右のものは、入りきらなければ出さない。
    pub fn mode_line(&self, w: &WindowFrame, measure: &dyn TextMeasure) -> Vec<(Segment, Rect)> {
        let gap = measure.x_at("  ", 2);
        let line =
            Rect { y: w.rect.y + w.rect.height - self.line_height, height: self.line_height, ..w.rect };
        let [left, right] = w.mode_line.segments();
        let widths =
            |all: &[Segment]| all.iter().map(|s| measure.x_at(&s.text, s.text.len()) + gap).sum::<f32>();
        let needed = widths(&left) + widths(&right) + PADDING * 2.;
        let mut placed = Vec::new();
        let mut put = |mut x: f32, all: Vec<Segment>| {
            for segment in all {
                let width = measure.x_at(&segment.text, segment.text.len());
                placed.push((segment, Rect { x, width, ..line }));
                x += width + gap;
            }
        };
        let start = line.x + line.width - PADDING - (widths(&right) - gap);
        put(line.x + PADDING, left);
        if needed < line.width {
            put(start, right);
        }
        placed
    }

    /// 境目をつかめる範囲。
    pub fn grip(&self, border: &Border) -> Rect {
        let r = border.rect;
        match border.axis {
            Axis::Row => Rect { x: r.x - BORDER_GRIP, width: BORDER_GRIP * 2., ..r },
            Axis::Column => Rect { y: r.y - BORDER_GRIP, height: BORDER_GRIP * 2., ..r },
        }
    }

    /// モードラインを除いた、本文を出す高さ。
    pub fn body(&self, w: &WindowFrame) -> Rect {
        Rect { height: (w.rect.height - self.line_height).max(0.), ..w.rect }
    }

    pub fn row_y(&self, w: &WindowFrame, row: usize) -> f32 {
        w.rect.y + (row as f32 - w.hidden) * self.line_height
    }

    pub fn bottom_y(&self) -> f32 {
        self.height - self.line_height
    }

    /// スクロールバーのつまみ。1 画面に収まるなら無い。
    pub fn thumb(&self, w: &WindowFrame) -> Option<Rect> {
        let (size, progress) = w.scroll?;
        let body = self.body(w);
        let height = (body.height * size as f32).max(MIN_THUMB_HEIGHT).min(body.height);
        Some(Rect {
            x: body.x + body.width - SCROLLBAR_WIDTH,
            y: body.y + (body.height - height) * progress as f32,
            width: SCROLLBAR_WIDTH,
            height,
        })
    }

    /// つまみを動かした先の進み具合。
    pub fn progress(&self, w: &WindowFrame, y: f32, grab: f32) -> f64 {
        let (body, thumb) = (self.body(w), self.thumb(w).map_or(0., |t| t.height));
        let room = (body.height - thumb).max(1.);
        f64::from((y - grab - body.y) / room).clamp(0., 1.)
    }

    pub fn hit(&self, frame: &Frame, measure: &dyn TextMeasure, x: f32, y: f32) -> Option<Hit> {
        let inside = |r: Rect| contains(r, x, y);
        if let Some(border) = frame.borders.iter().find(|b| inside(self.grip(b))) {
            return Some(Hit::Border(border.clone()));
        }
        if let Some(bar) = frame.tabs.as_ref().filter(|bar| inside(bar.rect)) {
            let places = self.tabs(bar, measure);
            let (tab, place) = bar.tabs.iter().zip(places).find(|(_, p)| inside(p.all))?;
            let is_close = inside(place.close);
            return Some(if is_close { Hit::CloseTab(tab.buffer) } else { Hit::Tab(tab.buffer) });
        }
        let w = frame.windows.iter().find(|w| inside(w.rect))?;
        if !inside(self.body(w)) {
            let pressed = self.mode_line(w, measure).into_iter().find(|(_, r)| inside(*r));
            let action = pressed.and_then(|(segment, _)| segment.action)?;
            return Some(Hit::Press { window: w.id, action });
        }
        if let Some(thumb) = self.thumb(w).filter(|t| x >= t.x) {
            // つまみの外を押したら、つまみの真ん中をそこへ持ってくる
            let grab = if inside(thumb) { y - thumb.y } else { thumb.height / 2. };
            return Some(Hit::Thumb { window: w.id, grab });
        }
        Some(Hit::Text(w.id))
    }

    /// 段の中のカーソル。`x` と `y` は、段の左上。
    pub fn cursor(&self, row: &CaretRow<'_>, is_block: bool, measure: &dyn TextMeasure) -> Rect {
        let CaretRow { text, byte, x, y, fonts } = *row;
        let own = measure.in_fonts(fonts);
        let measure = own.as_deref().unwrap_or(measure);
        let left = measure.x_at(text, byte);
        let next = text[byte..].chars().next().map_or(byte, |c| byte + c.len_utf8());
        let width = match measure.x_at(text, next) - left {
            _ if !is_block => CURSOR_WIDTH,
            w if w > 0. => w,
            _ => measure.x_at("0", 1),
        };
        Rect { x: x + left, y, width, height: self.line_height }
    }

    /// ペインの中の、カーソルのある段。
    pub fn cursor_row<'f>(&self, w: &'f WindowFrame) -> Option<CaretRow<'f>> {
        let Cursor { row, byte } = w.cursor?;
        let (y, row) = (self.row_y(w, row), &w.rows[row]);
        Some(CaretRow { text: &row.text, byte, x: w.rect.x + w.gutter - row.scroll_x, y, fonts: &w.fonts })
    }

    /// 横に送った段が、行番号の上に出ない範囲。
    pub fn row_clip(&self, w: &WindowFrame, row: &Row) -> Rect {
        let body = self.body(w);
        let left = if row.scroll_x > 0. { w.rect.x + w.gutter } else { w.rect.x };
        Rect { x: left, width: (body.x + body.width - left).max(0.), ..body }
    }

    /// 打った文字が入る所のカーソル。
    pub fn caret(&self, frame: &Frame, measure: &dyn TextMeasure) -> Option<CaretPlace> {
        let row = self.caret_row(frame, measure)?;
        if matches!(frame.bottom, Bottom::Prompt { .. }) {
            let line = Rect { x: 0., y: self.bottom_y(), width: self.width, height: self.line_height };
            let rect = self.cursor(&row, false, measure);
            return Some(CaretPlace { place: Place::Prompt, rect, is_block: false, clip: line, pane: line });
        }
        let w = frame.windows.iter().find(|w| w.is_active)?;
        let is_block = w.mode_line.is_overwrite;
        Some(CaretPlace {
            place: Place::Pane(w.id, w.buffer),
            rect: self.cursor(&row, is_block, measure),
            is_block,
            clip: self.row_clip(w, &w.rows[w.cursor?.row]),
            pane: self.body(w),
        })
    }

    /// 打った文字が入る段。
    pub fn caret_row<'f>(&self, frame: &'f Frame, measure: &dyn TextMeasure) -> Option<CaretRow<'f>> {
        if let Bottom::Prompt { label, input, cursor, .. } = &frame.bottom {
            let x = measure.x_at(label, label.len());
            return Some(CaretRow { text: &input.text, byte: *cursor, x, y: self.bottom_y(), fonts: &[] });
        }
        self.cursor_row(frame.windows.iter().find(|w| w.is_active)?)
    }
}
