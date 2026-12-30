//! `Frame` のどこがウィンドウのどこにあるか。描く側とマウスの側が同じ式を使う。

use constants::ui::{BORDER_GRIP, CURSOR_WIDTH, MIN_THUMB_HEIGHT, PADDING, TAB_TITLE_WIDTH};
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

/// 段が続いているのに切れている印。
pub const CUT: &str = "…";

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

    /// モードラインの文字と、その置き場所。入りきらなければ、無くても困らないものから省く。
    pub fn mode_line(&self, w: &WindowFrame, margin: f32, measure: &dyn TextMeasure) -> Vec<(Segment, Rect)> {
        let gap = measure.x_at("  ", 2);
        let line = self.mode_line_rect(w);
        let width = |s: &Segment| measure.x_at(&s.text, s.text.len());
        let mut sides = w.mode_line.segments();
        let total = |sides: &[Vec<Segment>; 2]| sides.iter().flatten().map(|s| width(s) + gap).sum::<f32>();
        while total(&sides) - gap > line.width - margin * 2.
            && let Some(rank) = sides.iter().flatten().map(|s| s.rank).max().filter(|r| *r > 0)
        {
            sides.iter_mut().for_each(|side| side.retain(|s| s.rank < rank));
        }
        let [left, right] = sides;
        let mut placed = Vec::new();
        let mut put = |mut x: f32, all: Vec<Segment>| {
            for segment in all {
                let width = width(&segment);
                placed.push((segment, Rect { x, width, ..line }));
                x += width + gap;
            }
        };
        let right_width = right.iter().map(|s| width(s) + gap).sum::<f32>() - gap;
        put(line.x + margin, left);
        put(line.x + line.width - margin - right_width, right);
        placed
    }

    /// ペインのうち、本文でない所。
    pub fn mode_line_rect(&self, w: &WindowFrame) -> Rect {
        let y = if w.body.y > w.rect.y { w.rect.y } else { w.body.y + w.body.height };
        Rect { y, height: w.rect.height - w.body.height, ..w.rect }
    }

    /// 1 行の文字を、帯の縦の真ん中に置いたときの上端。
    pub fn text_y(&self, band: Rect) -> f32 {
        band.y + ((band.height - self.line_height) / 2.).round()
    }

    /// 境目をつかめる範囲。
    pub fn grip(&self, border: &Border) -> Rect {
        let r = border.rect;
        match border.axis {
            Axis::Row => Rect { x: r.x - BORDER_GRIP, width: BORDER_GRIP * 2., ..r },
            Axis::Column => Rect { y: r.y - BORDER_GRIP, height: BORDER_GRIP * 2., ..r },
        }
    }

    pub fn row_y(&self, w: &WindowFrame, row: usize) -> f32 {
        w.body.y + w.edge + (row as f32 - w.hidden) * self.line_height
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

    /// つまみを動かした先の進み具合。
    pub fn progress(&self, w: &WindowFrame, y: f32, grab: f32) -> f64 {
        let (body, thumb) = (w.body, self.thumb(w).map_or(0., |t| t.height));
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
        if !inside(w.body) {
            let pressed = self.mode_line(w, frame.margin, measure);
            let pressed = pressed.into_iter().find(|(_, r)| inside(*r));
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
        let end = w.body.x + w.body.width;
        let limit = self.tail(w, row, measure).map_or(end - w.right, |x| x - margin);
        let start = w.rect.x + w.gutter;
        let origin = start - row.scroll_x;
        // 折り返した段の終わりの空白は、はみ出していてよい
        let is_cut = w.mode_line.wrap.is_none() && {
            // どの文字も行の高さより広くないので、短い段は測らずに済む
            origin + row.text.len() as f32 * self.line_height > limit
                && origin + measure.x_at(&row.text, row.text.len()) > limit
        };
        let mark = measure.x_at(CUT, CUT.len());
        let byte_at = |x: f32| measure.byte_at(&row.text, x - origin);
        let x_at = |byte: usize| measure.x_at(&row.text, byte) + origin;
        let is_scrolled = row.scroll_x > 0.;
        let left = if is_scrolled {
            let at = byte_at(start + mark);
            let next = row.text[at..].chars().next().map_or(at, |c| at + c.len_utf8());
            x_at(next)
        } else {
            w.rect.x
        };
        let right = match (is_cut, row.tail.is_some()) {
            (true, _) => x_at(byte_at(limit - mark)),
            (false, true) => limit,
            (false, false) => end,
        };
        (Rect { x: left, width: (right - left).max(0.), ..w.body }, [is_scrolled, is_cut])
    }

    /// 右の端に寄せて出す文字の左端。狭ければ、段の半分までにとどめる。
    pub fn tail(&self, w: &WindowFrame, row: &Row, measure: &dyn TextMeasure) -> Option<f32> {
        let (tail, _) = row.tail.as_ref()?;
        let right = w.body.x + w.body.width - w.right;
        Some((right - measure.x_at(tail, tail.len())).max(w.body.x + w.body.width / 2.))
    }

    /// 打った文字が入る所のカーソル。
    pub fn caret(&self, frame: &Frame, measure: &dyn TextMeasure) -> Option<CaretPlace> {
        let row = self.caret_row(frame, measure)?;
        if matches!(frame.bottom, Bottom::Prompt { .. }) {
            let line = frame.bottom_rect;
            let rect = self.cursor(&row, false, measure);
            return Some(CaretPlace { place: Place::Prompt, rect, is_block: false, clip: line, pane: line });
        }
        let w = frame.windows.iter().find(|w| w.is_active)?;
        let is_block = w.mode_line.is_overwrite;
        Some(CaretPlace {
            place: Place::Pane(w.id, w.buffer),
            rect: self.cursor(&row, is_block, measure),
            is_block,
            clip: self.row_clip(w, &w.rows[w.cursor?.row], frame.margin, measure).0,
            pane: w.body,
        })
    }

    /// 打った文字が入る段。
    pub fn caret_row<'f>(&self, frame: &'f Frame, measure: &dyn TextMeasure) -> Option<CaretRow<'f>> {
        if let Bottom::Prompt { label, input, cursor, .. } = &frame.bottom {
            let x = frame.bottom_rect.x + frame.margin + measure.x_at(label, label.len()) - input.scroll_x;
            let y = self.text_y(frame.bottom_rect);
            return Some(CaretRow { text: &input.text, byte: *cursor, x, y, fonts: &[] });
        }
        self.cursor_row(frame.windows.iter().find(|w| w.is_active)?)
    }
}
