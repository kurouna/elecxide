//! `Frame` のどこがウィンドウのどこにあるか。描く側とマウスの側が同じ式を使う。

use constants::ui::{MIN_THUMB_HEIGHT, SCROLLBAR_WIDTH};
use editor::{Bottom, Cursor, Frame, Rect, TextMeasure, WindowFrame, WindowId};

/// ウィンドウの中のペインの配置。
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub height: f32,
    pub line_height: f32,
}

/// ポインタの下にあるもの。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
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

impl Geometry {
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

    pub fn hit(&self, frame: &Frame, x: f32, y: f32) -> Option<Hit> {
        let inside = |r: Rect| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
        let w = frame.windows.iter().find(|w| inside(self.body(w)))?;
        if let Some(thumb) = self.thumb(w).filter(|t| x >= t.x) {
            // つまみの外を押したら、つまみの真ん中をそこへ持ってくる
            let grab = if inside(thumb) { y - thumb.y } else { thumb.height / 2. };
            return Some(Hit::Thumb { window: w.id, grab });
        }
        Some(Hit::Text(w.id))
    }

    /// 打った文字が入る段。
    pub fn caret_row<'f>(&self, frame: &'f Frame, measure: &dyn TextMeasure) -> Option<CaretRow<'f>> {
        if let Bottom::Prompt { label, input, cursor, .. } = &frame.bottom {
            let x = measure.x_at(label, label.len());
            return Some(CaretRow { text: &input.text, byte: *cursor, x, y: self.bottom_y(), fonts: &[] });
        }
        let w = frame.windows.iter().find(|w| w.is_active)?;
        let Cursor { row, byte } = w.cursor?;
        let (y, row) = (self.row_y(w, row), &w.rows[row]);
        Some(CaretRow { text: &row.text, byte, x: w.rect.x + w.gutter - row.scroll_x, y, fonts: &w.fonts })
    }
}
