//! `Frame` を描く。何も決めず、覚えもしない。

use std::rc::Rc;

use constants::style::RECORDING;
use constants::ui::{BADGE_RADIUS, BORDER, CURSOR_WIDTH, FAINT, MIN_POPUP_WIDTH, PADDING, QUIET};
use editor::{Bottom, CursorShape, Frame, Popup, Rect, Row, TabBar, TextMeasure, Tone, WindowFrame};
use gpui::{App, Bounds, ContentMask, Hsla, Pixels, ShapedLine, TextAlign, Window, fill, point, px, size};
use style::{Color, Face, Part, Style, Theme, segments};

use crate::draw::measure::{Metrics, places};
use crate::layout::geometry::{CUT, Geometry};

#[derive(Clone)]
pub(crate) struct Painter {
    pub frame: Rc<Frame>,
    pub theme: Rc<Theme>,
    pub metrics: Metrics,
    pub geometry: Geometry,
    pub preedit_popup: Option<Rc<Popup>>,
}

pub(crate) fn hsla(color: Color) -> Hsla {
    gpui::rgba(color.0).into()
}

pub(crate) fn bounds(r: Rect) -> Bounds<Pixels> {
    Bounds { origin: point(px(r.x), px(r.y)), size: size(px(r.width), px(r.height)) }
}

impl Painter {
    /// `paint` が同じ絵になる。
    pub fn looks_like(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.theme, &other.theme)
            && self.geometry == other.geometry
            && self.metrics.is(&other.metrics)
            && self.frame == other.frame
    }

    /// 本文。打っている所のカーソルと候補は、上の層が描く。
    pub fn paint(&self, window: &mut Window, cx: &mut App) {
        let Geometry { width, height, .. } = self.geometry;
        let all = Rect { x: 0., y: 0., width, height };
        window.paint_quad(fill(bounds(all), hsla(self.theme.color(Part::Background))));
        for w in &self.frame.windows {
            window.with_content_mask(Some(ContentMask { bounds: bounds(w.rect) }), |window| {
                // 書体が違うのは本文だけで、モードラインはどのペインも同じにする
                Self { metrics: self.metrics.of(&w.fonts), ..self.clone() }.window(w, window, cx);
                self.mode_line(w, window, cx);
            });
        }
        self.frame.tabs.iter().for_each(|bar| self.tabs(bar, window, cx));
        self.bottom(window, cx);
    }

    /// 本文に重ねる候補。
    pub fn popups(&self, window: &mut Window, cx: &mut App) {
        if let Bottom::Prompt { popup, .. } = &self.frame.bottom
            && !popup.items.is_empty()
        {
            let height = popup.items.len() as f32 * self.line_height();
            let bottom = self.frame.bottom_rect;
            let rect = Rect { y: bottom.y - height, height, ..bottom };
            self.popup(popup, rect, self.frame.margin, window, cx);
        }
        if let Some(popup) = &self.preedit_popup {
            self.preedit_popup(popup, window, cx);
        }
    }

    /// 決まった大きさの絵文字。
    pub fn emoji(&self, s: &str, x: f32, y: f32, size: f32, window: &mut Window, cx: &mut App) {
        let shaped = self.metrics.shape_at(px(size), s);
        self.glyphs(&shaped, x, y, window, cx);
    }

    fn line_height(&self) -> f32 {
        self.geometry.line_height
    }

    fn line(&self, x: f32, y: f32, width: f32) -> Rect {
        Rect { x, y, width, height: self.line_height() }
    }

    /// 段の文字。`y` は段の上。
    fn text(&self, shaped: &ShapedLine, x: f32, y: f32, window: &mut Window, cx: &mut App) {
        self.glyphs(shaped, x, y + self.metrics.drop_of(shaped), window, cx);
    }

    fn glyphs(&self, shaped: &ShapedLine, x: f32, y: f32, window: &mut Window, cx: &mut App) {
        let origin = point(px(x), px(y));
        // 描けない文字があっても、ほかの行は描く
        let _ = shaped.paint(origin, px(self.line_height()), TextAlign::Left, None, window, cx);
    }

    /// 1 色の文字。返すのは幅。
    fn label(&self, s: &str, x: f32, y: f32, color: Color, window: &mut Window, cx: &mut App) -> f32 {
        self.styled(s, Style::default(), x, y, color, window, cx)
    }

    #[expect(clippy::too_many_arguments, reason = "`label` に見た目を足しただけの、内側の道具")]
    fn styled(
        &self,
        s: &str,
        style: Style,
        x: f32,
        y: f32,
        color: Color,
        window: &mut Window,
        cx: &mut App,
    ) -> f32 {
        let glyphs = self.metrics.glyphs(s);
        let shaped = self.metrics.shape(&glyphs.text, &[(glyphs.text.len(), style)], hsla(color));
        self.text(&shaped, x, y, window, cx);
        shaped.width().into()
    }

    fn window(&self, w: &WindowFrame, window: &mut Window, cx: &mut App) {
        let body = w.body;
        window.with_content_mask(Some(ContentMask { bounds: bounds(body) }), |window| {
            // 今いる行の番号は、明るくする
            let current = w.cursor.filter(|_| w.is_active).and_then(|c| Some(w.rows.get(c.row)?.line));
            let here = self.theme.color(Part::Foreground).faded(QUIET);
            let digit = self.metrics.advance("0");
            for (i, row) in w.rows.iter().enumerate() {
                let y = self.geometry.row_y(w, i);
                if let Some(tint) = row.tint
                    && let Some(color) = self.theme.style(tint).background
                {
                    window.paint_quad(fill(bounds(self.line(w.rect.x, y, w.rect.width)), hsla(color)));
                }
                let margin = self.frame.margin;
                if let Some((tail, face)) = &row.tail
                    && let Some(x) = self.geometry.tail(w, row, &self.metrics)
                {
                    let color = self.theme.style(*face).color.unwrap_or(self.theme.color(Part::Foreground));
                    self.label(tail, x, y, color, window, cx);
                }
                let (text, cuts) = self.geometry.row_clip(w, row, margin, &self.metrics);
                let places = [text.x - self.metrics.advance(CUT), text.x + text.width];
                for (_, x) in cuts.into_iter().zip(places).filter(|(is_cut, _)| *is_cut) {
                    let quiet = self.theme.color(Part::Foreground).faded(QUIET);
                    self.label(CUT, x, y, quiet, window, cx);
                }
                window.with_content_mask(Some(ContentMask { bounds: bounds(text) }), |window| {
                    let x = self.geometry.row_x(w, row);
                    self.row(row, x, y, self.theme.color(Part::Foreground), window, cx);
                });
                if let Some((sign, face)) = row.sign {
                    let color = self.theme.style(face).color.unwrap_or(self.theme.color(Part::Foreground));
                    let x = w.rect.x + w.gutter - margin - digit;
                    self.label(sign.encode_utf8(&mut [0; 4]), x, y, color, window, cx);
                }
                if let Some(number) = row.number {
                    let number = number.to_string();
                    let width = self.metrics.width(&number);
                    self.label(
                        &number,
                        w.rect.x + w.gutter - margin - w.signs - width,
                        y,
                        if current == Some(row.line) { here } else { self.theme.color(Part::LineNumber) },
                        window,
                        cx,
                    );
                }
            }
            let is_typing = w.is_active && !matches!(self.frame.bottom, Bottom::Prompt { .. });
            if let Some(row) = self.geometry.cursor_row(w).filter(|_| !is_typing) {
                self.cursor(row.shape, self.geometry.cursor(&row, &self.metrics), false, window);
            }
            for label in &w.labels {
                let Some(row) = w.rows.get(label.row) else { continue };
                let x = self.geometry.row_x(w, row) + self.metrics.x_at(&row.text, label.byte);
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
            if let Some(inset) = self.geometry.drawn_thumb(w) {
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

    /// カーソルの形。`is_lit` でなければ、打っている所ではないと分かるように控えめに描く。
    pub fn cursor(&self, shape: CursorShape, at: Rect, is_lit: bool, window: &mut Window) {
        let color = hsla(self.theme.color(Part::Cursor));
        let (at, color) = match shape {
            CursorShape::Block if !is_lit => {
                let frame = fill(bounds(at), gpui::transparent_black()).border_widths(px(BORDER));
                return window.paint_quad(frame.border_color(color));
            }
            CursorShape::Underline => {
                (Rect { y: at.y + at.height - CURSOR_WIDTH, height: CURSOR_WIDTH, ..at }, color)
            }
            CursorShape::Bar | CursorShape::Block => (at, color),
        };
        window.paint_quad(fill(bounds(at), if is_lit { color } else { color.opacity(FAINT) }));
    }

    /// 四角いカーソルの中の文字。地の色で描き直し、カーソルの色の上でも読めるようにする。
    pub fn under_cursor(&self, at: Rect, window: &mut Window, cx: &mut App) {
        let Some(caret) = self.geometry.caret_row(&self.frame, &self.metrics) else { return };
        let row = match &self.frame.bottom {
            Bottom::Prompt { input, .. } => Some(input),
            Bottom::Echo(_) => {
                let active = self.frame.windows.iter().find(|w| w.is_active);
                active.and_then(|w| w.rows.get(w.cursor?.row))
            }
        };
        let Some(row) = row else { return };
        let metrics = self.metrics.of(caret.fonts);
        let glyphs = metrics.glyphs(&row.text);
        let runs = segments(row.text.len(), &row.spans, &self.theme).into_iter().map(|(range, style)| {
            let plain = Style { color: None, ..style };
            (glyphs.to_shown(range.end) - glyphs.to_shown(range.start), plain)
        });
        let ink = hsla(self.theme.color(Part::Background));
        let shaped = metrics.shape(&glyphs.text, &runs.collect::<Vec<_>>(), ink);
        window.with_content_mask(Some(ContentMask { bounds: bounds(at) }), |window| {
            self.glyphs(&shaped, caret.x, caret.y + metrics.drop_of(&shaped), window, cx);
        });
    }

    fn row(&self, row: &Row, x: f32, y: f32, color: Color, window: &mut Window, cx: &mut App) {
        let segments = segments(row.text.len(), &row.spans, &self.theme);
        let glyphs = self.metrics.glyphs(&row.text);
        let runs: Vec<_> = segments
            .iter()
            .map(|(r, style)| (glyphs.to_shown(r.end) - glyphs.to_shown(r.start), *style))
            .collect();
        let shaped = self.metrics.shape(&glyphs.text, &runs, hsla(color));
        // 字を飾るだけの段が多いので、要るときだけ求める
        let places = std::cell::LazyCell::new(|| places(&shaped));
        for (range, style) in &segments {
            if let Some(background) = style.background {
                for (left, right) in places.spans(&(glyphs.to_shown(range.start)..glyphs.to_shown(range.end)))
                {
                    window.paint_quad(fill(bounds(self.line(x + left, y, right - left)), hsla(background)));
                }
            }
        }
        if row.region_continues
            && let Some(background) = self.theme.style(Face::Region).background
        {
            let newline = self.line(x + f32::from(shaped.width()), y, self.metrics.advance("0") / 2.);
            window.paint_quad(fill(bounds(newline), hsla(background)));
        }
        self.text(&shaped, x, y, window, cx);
    }

    fn mode_line(&self, w: &WindowFrame, window: &mut Window, cx: &mut App) {
        let t = &self.theme;
        let (background, foreground) = if w.mode_line.is_recording {
            (Color(RECORDING[0]), Color(RECORDING[1]))
        } else if w.is_active {
            (t.color(Part::ModeLineBackground), t.color(Part::ModeLineForeground))
        } else {
            (t.color(Part::InactiveModeLineBackground), t.color(Part::InactiveModeLineForeground))
        };
        let line = self.geometry.mode_line_rect(w);
        let y = self.geometry.text_y(line);
        window.paint_quad(fill(bounds(line), hsla(background)));
        for (segment, at, joint) in self.geometry.mode_line(w, self.frame.margin, &self.metrics) {
            if joint > 0. {
                self.label(segment.joint, at.x - joint, y, foreground, window, cx);
            }
            let style = Style { bold: segment.tone == Tone::Strong, ..Style::default() };
            let color = match segment.tone {
                Tone::Plain | Tone::Strong => foreground,
                Tone::Quiet => foreground.faded(QUIET),
                // 地と文字を入れ替えれば、どの配色でも目立ち、必ず読める
                Tone::Badge => {
                    let pad = self.metrics.advance("0") / 2.;
                    let chip =
                        Rect { x: at.x - pad, y, width: at.width + pad * 2., height: self.line_height() };
                    let chip = fill(bounds(chip), hsla(foreground)).corner_radii(px(BADGE_RADIUS));
                    window.paint_quad(chip);
                    background
                }
            };
            self.styled(&segment.text, style, at.x, y, color, window, cx);
        }
    }

    fn tabs(&self, bar: &TabBar, window: &mut Window, cx: &mut App) {
        let t = &self.theme;
        let quiet = t.color(Part::InactiveModeLineForeground);
        window.with_content_mask(Some(ContentMask { bounds: bounds(bar.rect) }), |window| {
            window.paint_quad(fill(bounds(bar.rect), hsla(t.color(Part::InactiveModeLineBackground))));
            let text_y = self.geometry.text_y(bar.rect);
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
                let inset = (place.close.width - self.metrics.width(mark)) / 2.;
                self.label(mark, place.close.x + inset, text_y, quiet, window, cx);
            }
        });
    }

    fn bottom(&self, window: &mut Window, cx: &mut App) {
        let (all, y) = (self.frame.bottom_rect, self.geometry.text_y(self.frame.bottom_rect));
        let color = self.theme.color(Part::MinibufferForeground);
        window.paint_quad(fill(bounds(all), hsla(self.theme.color(Part::MinibufferBackground))));
        let start = all.x + self.frame.margin;
        match &self.frame.bottom {
            Bottom::Echo(message) => _ = self.label(message, start, y, color, window, cx),
            Bottom::Prompt { label, input, notice, .. } => {
                let prompt = self.theme.style(Face::Prompt).color.unwrap_or(color);
                let x = start + self.label(label, start, y, prompt, window, cx);
                let field = Rect { x, width: (all.x + all.width - x).max(0.), ..all };
                window.with_content_mask(Some(ContentMask { bounds: bounds(field) }), |window| {
                    let x = x - input.scroll_x;
                    self.row(input, x, y, color, window, cx);
                    if let Some(notice) = notice {
                        let end = x + self.metrics.width(&input.text);
                        self.label(&format!("  {notice}"), end, y, prompt, window, cx);
                    }
                });
            }
        }
    }

    fn preedit_popup(&self, popup: &Popup, window: &mut Window, cx: &mut App) {
        let Some(caret) = self.geometry.caret_row(&self.frame, &self.metrics) else { return };
        let widest = popup.items.iter().map(|s| self.metrics.width(s)).fold(MIN_POPUP_WIDTH, f32::max);
        let (width, height) = (widest + PADDING * 2., popup.items.len() as f32 * self.line_height());
        let below = caret.y + self.line_height();
        let y = if below + height <= self.geometry.height { below } else { (caret.y - height).max(0.) };
        let x = (caret.x + self.metrics.of(caret.fonts).x_at(caret.text, caret.byte))
            .min(self.geometry.width - width)
            .max(0.);
        self.popup(popup, Rect { x, y, width, height }, PADDING, window, cx);
    }

    /// `margin` は、端と文字の間。
    fn popup(&self, popup: &Popup, rect: Rect, margin: f32, window: &mut Window, cx: &mut App) {
        let t = &self.theme;
        let width = |s: &str| self.metrics.width(s);
        // 説明は、いちばん長い候補の右にそろえる
        let gap = width("   ");
        let widest =
            popup.items.iter().filter(|_| !popup.notes.is_empty()).map(|s| width(s)).fold(0., f32::max);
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
                self.label(item, rect.x + margin, y, t.color(Part::Foreground), window, cx);
                let Some([about, tail]) = popup.notes.get(i) else { continue };
                let quiet = t.color(Part::Foreground).faded(QUIET);
                let right = rect.x + rect.width - margin - width(tail);
                self.label(tail, right, y, quiet, window, cx);
                let left = rect.x + margin + widest + gap;
                let space = Rect { width: (right - gap - left).max(0.), ..self.line(left, y, 0.) };
                window.with_content_mask(Some(ContentMask { bounds: bounds(space) }), |window| {
                    self.label(about, left, y, quiet, window, cx);
                });
            }
        });
    }
}
