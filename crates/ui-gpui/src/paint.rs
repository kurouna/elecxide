//! `Frame` を描く。何も決めず、覚えもしない。

use std::rc::Rc;

use constants::ui::{BORDER, CURSOR_WIDTH, FAINT, MIN_POPUP_WIDTH, PADDING};
use editor::{Bottom, Frame, Popup, Rect, Row, TabBar, TextMeasure, WindowFrame};
use gpui::{App, Bounds, ContentMask, Hsla, Pixels, ShapedLine, TextAlign, Window, fill, point, px, size};
use style::{Color, Face, Part, Style, Theme, segments};

use crate::geometry::Geometry;
use crate::measure::Metrics;

#[derive(Clone)]
pub(crate) struct Painter {
    pub frame: Rc<Frame>,
    pub theme: Rc<Theme>,
    pub metrics: Metrics,
    pub geometry: Geometry,
    pub width: f32,
    pub preedit_popup: Option<Popup>,
}

fn hsla(color: Color) -> Hsla {
    gpui::rgba(color.0).into()
}

pub(crate) fn bounds(r: Rect) -> Bounds<Pixels> {
    Bounds { origin: point(px(r.x), px(r.y)), size: size(px(r.width), px(r.height)) }
}

impl Painter {
    pub fn paint(&self, window: &mut Window, cx: &mut App) {
        let all = Rect { x: 0., y: 0., width: self.width, height: self.geometry.height };
        window.paint_quad(fill(bounds(all), hsla(self.theme.color(Part::Background))));
        for w in &self.frame.windows {
            window.with_content_mask(Some(ContentMask { bounds: bounds(w.rect) }), |window| {
                // 書体が違うのは本文だけで、モードラインはどのペインも同じにする
                Self { metrics: self.metrics.of(&w.fonts), ..self.clone() }.window(w, window, cx);
                let body = self.geometry.body(w);
                self.mode_line(w, body.y + body.height, window, cx);
            });
        }
        self.frame.tabs.iter().for_each(|bar| self.tabs(bar, window, cx));
        self.bottom(window, cx);
        if let Some(popup) = &self.preedit_popup {
            self.preedit_popup(popup, window, cx);
        }
    }

    fn line_height(&self) -> f32 {
        self.geometry.line_height
    }

    fn line(&self, x: f32, y: f32, width: f32) -> Rect {
        Rect { x, y, width, height: self.line_height() }
    }

    fn text(&self, shaped: &ShapedLine, x: f32, y: f32, window: &mut Window, cx: &mut App) {
        let origin = point(px(x), px(y));
        // 描けない文字があっても、ほかの行は描く
        let _ = shaped.paint(origin, px(self.line_height()), TextAlign::Left, None, window, cx);
    }

    /// 1 色の文字。返すのは幅。
    fn label(&self, s: &str, x: f32, y: f32, color: Color, window: &mut Window, cx: &mut App) -> f32 {
        let glyphs = self.metrics.glyphs(s);
        let shaped = self.metrics.shape(&glyphs.text, &[(glyphs.text.len(), Style::default())], hsla(color));
        self.text(&shaped, x, y, window, cx);
        shaped.width().into()
    }

    fn window(&self, w: &WindowFrame, window: &mut Window, cx: &mut App) {
        let body = self.geometry.body(w);
        window.with_content_mask(Some(ContentMask { bounds: bounds(body) }), |window| {
            for (i, row) in w.rows.iter().enumerate() {
                let y = self.geometry.row_y(w, i);
                if let Some(tint) = row.tint
                    && let Some(color) = self.theme.style(tint).background
                {
                    window.paint_quad(fill(bounds(self.line(w.rect.x, y, w.rect.width)), hsla(color)));
                }
                // 横に送った段が、行番号の上に出ないようにする
                let left = if row.scroll_x > 0. { w.rect.x + w.gutter } else { w.rect.x };
                let text = Rect { x: left, width: (body.x + body.width - left).max(0.), ..body };
                window.with_content_mask(Some(ContentMask { bounds: bounds(text) }), |window| {
                    let x = w.rect.x + w.gutter - row.scroll_x;
                    self.row(row, x, y, self.theme.color(Part::Foreground), window, cx);
                    if let Some(cursor) = w.cursor.filter(|c| c.row == i) {
                        let is_typing = w.is_active && !matches!(self.frame.bottom, Bottom::Prompt { .. });
                        self.cursor(row, cursor.byte, x, y, is_typing, w.mode_line.is_overwrite, window);
                    }
                });
                if let Some(number) = row.number {
                    let number = number.to_string();
                    let width = self.metrics.x_at(&number, number.len());
                    let digit = self.metrics.x_at("0", 1);
                    self.label(
                        &number,
                        w.rect.x + w.gutter - digit - width,
                        y,
                        self.theme.color(Part::LineNumber),
                        window,
                        cx,
                    );
                }
            }
            for label in &w.labels {
                let x = w.rect.x + w.gutter - w.rows[label.row].scroll_x;
                let x = x + self.metrics.x_at(&w.rows[label.row].text, label.byte);
                let spans = vec![(0..label.text.len(), Face::Label)];
                let text = Row { text: label.text.clone(), spans, ..Row::default() };
                self.row(
                    &text,
                    x,
                    self.geometry.row_y(w, label.row),
                    self.theme.color(Part::Foreground),
                    window,
                    cx,
                );
            }
            if let Some(thumb) = self.geometry.thumb(w) {
                let inset = Rect { x: thumb.x + 2., width: thumb.width - 4., ..thumb };
                window.paint_quad(
                    fill(bounds(inset), hsla(self.theme.color(Part::Scrollbar)))
                        .corner_radii(px(inset.width / 2.)),
                );
            }
        });
        if w.rect.x > 0. {
            let border = Rect { width: BORDER, ..w.rect };
            window.paint_quad(fill(bounds(border), hsla(self.theme.color(Part::PopupBorder))));
        }
    }

    fn row(&self, row: &Row, x: f32, y: f32, color: Color, window: &mut Window, cx: &mut App) {
        let segments = segments(row.text.len(), &row.spans, &self.theme);
        let glyphs = self.metrics.glyphs(&row.text);
        let runs: Vec<_> = segments
            .iter()
            .map(|(r, style)| (glyphs.to_shown(r.end) - glyphs.to_shown(r.start), *style))
            .collect();
        let shaped = self.metrics.shape(&glyphs.text, &runs, hsla(color));
        let at = |byte: usize| x + f32::from(shaped.x_for_index(glyphs.to_shown(byte)));
        for (range, style) in &segments {
            if let Some(background) = style.background {
                let (left, right) = (at(range.start), at(range.end));
                window.paint_quad(fill(bounds(self.line(left, y, right - left)), hsla(background)));
            }
        }
        if row.region_continues
            && let Some(background) = self.theme.style(Face::Region).background
        {
            let newline = self.line(at(row.text.len()), y, self.metrics.x_at("0", 1) / 2.);
            window.paint_quad(fill(bounds(newline), hsla(background)));
        }
        self.text(&shaped, x, y, window, cx);
    }

    #[expect(clippy::too_many_arguments, reason = "描く場所と状態だけで、まとめる意味のある組が無い")]
    fn cursor(
        &self,
        row: &Row,
        byte: usize,
        x: f32,
        y: f32,
        is_active: bool,
        block: bool,
        window: &mut Window,
    ) {
        let left = x + self.metrics.x_at(&row.text, byte);
        let next = row.text[byte..].chars().next().map_or(byte, |c| byte + c.len_utf8());
        let width = match self.metrics.x_at(&row.text, next) - self.metrics.x_at(&row.text, byte) {
            _ if !block => CURSOR_WIDTH,
            w if w > 0. => w,
            _ => self.metrics.x_at("0", 1),
        };
        let color = hsla(self.theme.color(Part::Cursor));
        let color = if is_active && !block { color } else { color.opacity(FAINT) };
        window.paint_quad(fill(bounds(self.line(left, y, width)), color));
    }

    fn mode_line(&self, w: &WindowFrame, y: f32, window: &mut Window, cx: &mut App) {
        let t = &self.theme;
        let (background, foreground) = if w.is_active {
            (t.color(Part::ModeLineBackground), t.color(Part::ModeLineForeground))
        } else {
            (t.color(Part::InactiveModeLineBackground), t.color(Part::InactiveModeLineForeground))
        };
        window.paint_quad(fill(bounds(self.line(w.rect.x, y, w.rect.width)), hsla(background)));
        for (segment, at) in self.geometry.mode_line(w, &self.metrics) {
            self.label(&segment.text, at.x, y, foreground, window, cx);
        }
    }

    fn tabs(&self, bar: &TabBar, window: &mut Window, cx: &mut App) {
        let t = &self.theme;
        let quiet = t.color(Part::InactiveModeLineForeground);
        window.with_content_mask(Some(ContentMask { bounds: bounds(bar.rect) }), |window| {
            window.paint_quad(fill(bounds(bar.rect), hsla(t.color(Part::InactiveModeLineBackground))));
            let text_y = bar.rect.y + (bar.rect.height - self.line_height()) / 2.;
            for (tab, place) in bar.tabs.iter().zip(self.geometry.tabs(bar, &self.metrics)) {
                if place.all.x > bar.rect.x + bar.rect.width || place.all.x + place.all.width < bar.rect.x {
                    continue;
                }
                let color = if tab.is_shown { t.color(Part::Foreground) } else { quiet };
                if tab.is_shown {
                    window.paint_quad(fill(bounds(place.all), hsla(t.color(Part::Background))));
                }
                window.with_content_mask(Some(ContentMask { bounds: bounds(place.title) }), |window| {
                    self.label(&tab.title, place.title.x, text_y, color, window, cx);
                });
                let mark = if tab.is_modified { "●" } else { "×" };
                let inset = (place.close.width - self.metrics.x_at(mark, mark.len())) / 2.;
                self.label(mark, place.close.x + inset, text_y, quiet, window, cx);
            }
        });
    }

    fn bottom(&self, window: &mut Window, cx: &mut App) {
        let y = self.geometry.bottom_y();
        let color = self.theme.color(Part::MinibufferForeground);
        window.paint_quad(fill(
            bounds(self.line(0., y, self.width)),
            hsla(self.theme.color(Part::MinibufferBackground)),
        ));
        match &self.frame.bottom {
            Bottom::Echo(message) => _ = self.label(message, 0., y, color, window, cx),
            Bottom::Prompt { label, input, cursor, notice, popup } => {
                let prompt = self.theme.style(Face::Prompt).color.unwrap_or(color);
                let x = self.label(label, 0., y, prompt, window, cx);
                self.row(input, x, y, color, window, cx);
                self.cursor(input, *cursor, x, y, true, false, window);
                if let Some(notice) = notice {
                    let end = x + self.metrics.x_at(&input.text, input.text.len());
                    self.label(&format!("  {notice}"), end, y, prompt, window, cx);
                }
                if !popup.items.is_empty() {
                    let height = popup.items.len() as f32 * self.line_height();
                    self.popup(popup, Rect { x: 0., y: y - height, width: self.width, height }, window, cx);
                }
            }
        }
    }

    fn preedit_popup(&self, popup: &Popup, window: &mut Window, cx: &mut App) {
        let Some(caret) = self.geometry.caret_row(&self.frame, &self.metrics) else { return };
        let widest =
            popup.items.iter().map(|s| self.metrics.x_at(s, s.len())).fold(MIN_POPUP_WIDTH, f32::max);
        let (width, height) = (widest + PADDING * 2., popup.items.len() as f32 * self.line_height());
        let below = caret.y + self.line_height();
        let y = if below + height <= self.geometry.height { below } else { (caret.y - height).max(0.) };
        let x = (caret.x + self.metrics.of(caret.fonts).x_at(caret.text, caret.byte))
            .min(self.width - width)
            .max(0.);
        self.popup(popup, Rect { x, y, width, height }, window, cx);
    }

    fn popup(&self, popup: &Popup, rect: Rect, window: &mut Window, cx: &mut App) {
        let t = &self.theme;
        window.with_content_mask(Some(ContentMask { bounds: bounds(rect) }), |window| {
            window.paint_quad(
                fill(bounds(rect), hsla(t.color(Part::PopupBackground)))
                    .border_widths(px(BORDER))
                    .border_color(hsla(t.color(Part::PopupBorder))),
            );
            for (i, item) in popup.items.iter().enumerate() {
                let y = rect.y + i as f32 * self.line_height();
                if popup.selected == Some(i)
                    && let Some(background) = t.style(Face::Selected).background
                {
                    window.paint_quad(fill(bounds(self.line(rect.x, y, rect.width)), hsla(background)));
                }
                self.label(item, rect.x + PADDING, y, t.color(Part::Foreground), window, cx);
            }
        });
    }
}
