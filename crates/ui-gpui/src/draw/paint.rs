//! `Frame` を描く。何も決めず、覚えもしない。

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use constants::style::RECORDING;
use constants::ui::{BADGE_RADIUS, BORDER, CURSOR_WIDTH, FAINT, MIN_POPUP_WIDTH, PADDING, QUIET};
use editor::{
    Bottom, CodeFrame, CursorShape, Frame, Icon, Popup, Rect, Row, Stroke, StrokeKind, TabBar, TextMeasure,
    Tone, Typeface, WindowFrame, WindowId,
};
use gpui::{
    App, Bounds, ContentMask, Corners, Hsla, Pixels, RenderImage, ShapedLine, TextAlign,
    TransformationMatrix, Window, fill, point, px, size,
};
use style::{Color, Face, Part, Style, Theme, segments};

use crate::draw::measure::{Metrics, Shaper, places};
use crate::layout::geometry::{CUT, Geometry, Piece, copy_label, cut_marks, text_y};

#[derive(Clone)]
pub(crate) struct Painter {
    pub frame: Rc<Frame>,
    pub theme: Rc<Theme>,
    pub metrics: Metrics,
    pub geometry: Geometry,
    pub popup: Option<Rc<Popup>>,
    /// ポインタのあるコードのかたまり。
    pub pointed_code: Option<(WindowId, usize)>,
    /// 画素にし終えた絵。`Frame` に出てくる順で、まだのものは `None`。
    pub pictures: Rc<[Option<Arc<RenderImage>>]>,
}

pub(crate) fn hsla(color: Color) -> Hsla {
    gpui::rgba(color.0).into()
}

pub(crate) fn bounds(r: Rect) -> Bounds<Pixels> {
    Bounds { origin: point(px(r.x), px(r.y)), size: size(px(r.width), px(r.height)) }
}

/// 段の一部を組む。`styles` は段の全体のもので、返すのは一部の分の、描く文字の長さと見た目。
fn shape(
    shaper: &Shaper,
    text: &str,
    part: Range<usize>,
    styles: &[(Range<usize>, Style)],
    color: Hsla,
) -> (ShapedLine, Vec<(usize, Style)>) {
    let glyphs = shaper.glyphs(&text[part.clone()]);
    let runs = styles.iter().filter_map(|(at, style)| {
        let (start, end) = (at.start.max(part.start), at.end.min(part.end));
        let shown = |at: usize| glyphs.to_shown(at - part.start);
        (start < end).then(|| (shown(end) - shown(start), *style))
    });
    let runs: Vec<_> = runs.collect();
    (shaper.shape(&glyphs.text, &runs, color), runs)
}

impl Painter {
    /// `paint` が同じ絵になる。
    pub fn looks_like(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.theme, &other.theme)
            && self.geometry == other.geometry
            && self.metrics.is(&other.metrics)
            && self.pointed_code == other.pointed_code
            && self.pictures.len() == other.pictures.len()
            && self.pictures.iter().zip(other.pictures.iter()).all(|(a, b)| match (a, b) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            })
            && self.frame == other.frame
    }

    /// 本文。打っている所のカーソルと候補は、上の層が描く。
    pub fn paint(&self, window: &mut Window, cx: &mut App) {
        let Geometry { width, height, .. } = self.geometry;
        let all = Rect { x: 0., y: 0., width, height };
        window.paint_quad(fill(bounds(all), hsla(self.theme.color(Part::Background))));
        let bars = self.of(Typeface::Bars);
        let mut pictures = self.pictures.iter();
        for w in &self.frame.windows {
            let pictures: Vec<_> = pictures.by_ref().take(w.pictures.len()).collect();
            window.with_content_mask(Some(ContentMask { bounds: bounds(w.rect) }), |window| {
                self.of(Typeface::Text(&w.fonts)).window(w, &pictures, window, cx);
                bars.mode_line(w, window, cx);
            });
        }
        self.frame.tabs.iter().for_each(|tabs| bars.tabs(tabs, window, cx));
        self.of(Typeface::Field).bottom(window, cx);
    }

    /// 別の書体で描くもの。段の高さも、その書体のものになる。
    fn of(&self, typeface: Typeface<'_>) -> Self {
        let metrics = self.metrics.of(typeface);
        let geometry = Geometry { line_height: metrics.line_height, ..self.geometry };
        Self { metrics, geometry, ..self.clone() }
    }

    /// 本文に重ねる候補。
    pub fn popups(&self, window: &mut Window, cx: &mut App) {
        if let Bottom::Prompt { popup, .. } = &self.frame.bottom
            && !popup.items.is_empty()
        {
            let painter = self.of(Typeface::Field);
            let height = popup.items.len() as f32 * painter.line_height();
            let bottom = self.frame.bottom_rect;
            let rect = Rect { y: bottom.y - height, height, ..bottom };
            painter.popup_in(popup, rect, self.frame.bottom_margin, window, cx);
        }
        if let Some(popup) = &self.popup {
            // 変換の候補は、打っている所の書体で出す
            let is_prompt = matches!(self.frame.bottom, Bottom::Prompt { .. });
            let typeface = if is_prompt { Typeface::Field } else { Typeface::Text(&[]) };
            self.of(typeface).popup_at_cursor(popup, window, cx);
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

    fn window(
        &self,
        w: &WindowFrame,
        pictures: &[&Option<Arc<RenderImage>>],
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds: bounds(w.body) }), |window| {
            for piece in Piece::ORDER {
                match piece {
                    Piece::Rows => self.rows(w, window, cx),
                    Piece::Pictures => self.pictures(w, pictures, window),
                    Piece::CopyButtons => self.copy_buttons(w, window, cx),
                    Piece::Cursor => self.quiet_cursor(w, window),
                    Piece::Labels => self.labels(w, window, cx),
                    Piece::Thumb => self.thumb(w, window),
                }
            }
        });
        if w.rect.x > 0. {
            let border = Rect { width: BORDER, ..w.rect };
            window.paint_quad(fill(bounds(border), hsla(self.theme.color(Part::PopupBorder))));
        }
    }

    fn rows(&self, w: &WindowFrame, window: &mut Window, cx: &mut App) {
        // 今いる行の番号は、明るくする
        let current = w.cursor.filter(|_| w.is_active).and_then(|c| Some(w.rows.get(c.row)?.line));
        let foreground = self.theme.color(Part::Foreground);
        let quiet = foreground.faded(QUIET);
        let (digit, margin) = (self.metrics.advance("0"), self.frame.margin);
        for (i, row) in w.rows.iter().enumerate() {
            let y = self.geometry.row_y(w, i);
            if let Some(tint) = row.tint
                && let Some(color) = self.theme.style(tint).background
            {
                window.paint_quad(fill(bounds(self.line(w.rect.x, y, w.rect.width)), hsla(color)));
            }
            if let Some((tail, face)) = &row.tail
                && let Some(x) = self.geometry.tail(w, row, &self.metrics)
            {
                let color = self.theme.style(*face).color.unwrap_or(foreground);
                self.label(tail, x, y, color, window, cx);
            }
            let clip @ (text, _) = self.geometry.row_clip(w, row, margin, &self.metrics);
            for mark in cut_marks(w, clip, &self.metrics) {
                self.label(CUT, mark.start, y, quiet, window, cx);
            }
            window.with_content_mask(Some(ContentMask { bounds: bounds(text) }), |window| {
                self.row(row, self.geometry.row_x(w, row), y, foreground, window, cx);
            });
            if let Some((sign, face)) = row.sign {
                let color = self.theme.style(face).color.unwrap_or(foreground);
                let x = w.rect.x + w.gutter - margin - digit;
                self.label(sign.encode_utf8(&mut [0; 4]), x, y, color, window, cx);
            }
            if let Some(number) = row.number {
                let number = number.to_string();
                let x = w.rect.x + w.gutter - margin - w.signs - self.metrics.width(&number);
                let is_here = current == Some(row.line);
                let color = if is_here { quiet } else { self.theme.color(Part::LineNumber) };
                self.label(&number, x, y, color, window, cx);
            }
        }
    }

    fn copy_buttons(&self, w: &WindowFrame, window: &mut Window, cx: &mut App) {
        // 写した印は、ポインタがよそへ動いても見せる
        for (n, code) in w.codes.iter().enumerate() {
            if code.is_copied || self.pointed_code == Some((w.id, n)) {
                self.copy_button(w, code, window, cx);
            }
        }
    }

    /// 打っていないペインのカーソル。
    fn quiet_cursor(&self, w: &WindowFrame, window: &mut Window) {
        let is_typing = w.is_active && !matches!(self.frame.bottom, Bottom::Prompt { .. });
        if let Some(row) = self.geometry.cursor_row(w).filter(|_| !is_typing) {
            self.cursor(row.shape, self.geometry.cursor(&row, &self.metrics), false, window);
        }
    }

    fn labels(&self, w: &WindowFrame, window: &mut Window, cx: &mut App) {
        for label in &w.labels {
            let Some(row) = w.rows.get(label.row) else { continue };
            let x = self.geometry.row_x(w, row) + row.arrangement.x_at(&row.text, label.byte, &self.metrics);
            let y = self.geometry.row_y(w, label.row);
            let spans = vec![(0..label.text.len(), Face::Label)];
            let text = Row { text: label.text.clone(), spans, ..Row::default() };
            self.row(&text, x, y, self.theme.color(Part::Foreground), window, cx);
        }
    }

    fn thumb(&self, w: &WindowFrame, window: &mut Window) {
        if let Some(inset) = self.geometry.drawn_thumb(w) {
            let thumb = fill(bounds(inset), hsla(self.theme.color(Part::Scrollbar)));
            window.paint_quad(thumb.corner_radii(px(inset.width / 2.)));
        }
    }

    fn copy_button(&self, w: &WindowFrame, code: &CodeFrame, window: &mut Window, cx: &mut App) {
        let t = &self.theme;
        let at = self.geometry.copy_button(w, code, &self.metrics);
        let button = fill(bounds(at), hsla(t.color(Part::PopupBackground)));
        let button = button.corner_radii(px(BADGE_RADIUS)).border_widths(px(BORDER));
        window.paint_quad(button.border_color(hsla(t.color(Part::PopupBorder))));
        // 狭いペインでは、ボタンが文字より細くなる
        window.with_content_mask(Some(ContentMask { bounds: bounds(at) }), |window| {
            self.label(copy_label(code), at.x + PADDING, at.y, t.color(Part::Foreground), window, cx);
        });
    }

    fn pictures(&self, w: &WindowFrame, images: &[&Option<Arc<RenderImage>>], window: &mut Window) {
        for (picture, image) in w.pictures.iter().zip(images) {
            let at = bounds(self.geometry.picture(w, picture));
            let Some(image) = image else {
                // 読んでいる間と、壊れていて開けないとき。空いているだけだと、何の場所か分からない
                let frame = fill(at, gpui::transparent_black()).border_widths(px(BORDER));
                window.paint_quad(frame.border_color(hsla(self.theme.color(Part::PopupBorder))));
                continue;
            };
            // 描けない絵があっても、ほかは描く
            let _ = window.paint_image(at, at, Corners::default(), (*image).clone(), 0, false);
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
            Bottom::Prompt { input, .. } => Some(&**input),
            Bottom::Echo(_) => {
                let active = self.frame.windows.iter().find(|w| w.is_active);
                active.and_then(|w| w.rows.get(w.cursor?.row))
            }
        };
        let Some(row) = row else { return };
        let styles = segments(row.text.len(), &row.spans, &self.theme).into_iter();
        let styles: Vec<_> = styles.map(|(at, style)| (at, Style { color: None, ..style })).collect();
        let ink = hsla(self.theme.color(Part::Background));
        let painter = self.of(caret.typeface);
        let shaper = painter.metrics.scaled(row.arrangement.size);
        window.with_content_mask(Some(ContentMask { bounds: bounds(at) }), |window| {
            for (part, x) in row.arrangement.parts(row.text.len()) {
                let shaped = shape(&shaper, &row.text, part, &styles, ink).0;
                painter.glyphs(&shaped, caret.x + x, caret.y + shaper.drop_of(&shaped), window, cx);
            }
        });
    }

    fn row(&self, row: &Row, x: f32, y: f32, color: Color, window: &mut Window, cx: &mut App) {
        row.strokes.iter().for_each(|stroke| self.stroke(stroke, x, y, window));
        let segments = segments(row.text.len(), &row.spans, &self.theme);
        let shaper = self.metrics.scaled(row.arrangement.size);
        let mut end = x;
        for (part, left) in row.arrangement.parts(row.text.len()) {
            let x = x + left;
            let (shaped, runs) = shape(&shaper, &row.text, part, &segments, hsla(color));
            // 字を飾るだけの段が多いので、要るときだけ求める
            let places = std::cell::LazyCell::new(|| places(&shaped));
            let mut start = 0;
            for (len, style) in runs {
                let at = start..start + len;
                start = at.end;
                let Some(background) = style.background else { continue };
                for (left, right) in places.spans(&at) {
                    window.paint_quad(fill(bounds(self.line(x + left, y, right - left)), hsla(background)));
                }
            }
            end = x + f32::from(shaped.width());
            self.glyphs(&shaped, x, y + shaper.drop_of(&shaped), window, cx);
        }
        if row.region_continues
            && let Some(background) = self.theme.style(Face::Region).background
        {
            let newline = self.line(end, y, self.metrics.advance("0") / 2.);
            window.paint_quad(fill(bounds(newline), hsla(background)));
        }
    }

    fn stroke(&self, stroke: &Stroke, x: f32, y: f32, window: &mut Window) {
        let style = self.theme.style(stroke.face);
        let Some(color) = style.background.or(style.color) else { return };
        let line = self.line(x + stroke.x, y, stroke.width);
        let rect = match stroke.kind {
            StrokeKind::Fill => line,
            StrokeKind::Middle => Rect { y: y + (line.height / 2.).floor(), height: BORDER, ..line },
            StrokeKind::Bottom => Rect { y: y + line.height - BORDER, height: BORDER, ..line },
        };
        window.paint_quad(fill(bounds(rect), hsla(color)));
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
        let y = text_y(line, self.line_height());
        window.paint_quad(fill(bounds(line), hsla(background)));
        for (segment, at, joint) in self.geometry.mode_line(w, &self.metrics) {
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
            match segment.icon {
                Some(icon) => self.icon(icon, at, color, window, cx),
                None => _ = self.styled(&segment.text, style, at.x, y, color, window, cx),
            }
        }
    }

    /// 絵を、置き場所の真ん中に、幅いっぱいの真四角で描く。
    fn icon(&self, icon: Icon, at: Rect, color: Color, window: &mut Window, cx: &App) {
        let (name, data): (_, &[u8]) = match icon {
            Icon::Pin => ("pin", include_bytes!("../../../../assets/icons/pin.svg")),
            Icon::Pinned => ("pinned", include_bytes!("../../../../assets/icons/pinned.svg")),
        };
        let place = Rect { y: at.y + ((at.height - at.width) / 2.).round(), height: at.width, ..at };
        let turned = TransformationMatrix::unit();
        // 描けなくても、押すことはできる
        let _ = window.paint_svg(bounds(place), name.into(), Some(data), turned, hsla(color), cx);
    }

    fn tabs(&self, bar: &TabBar, window: &mut Window, cx: &mut App) {
        let t = &self.theme;
        let quiet = t.color(Part::InactiveModeLineForeground);
        window.with_content_mask(Some(ContentMask { bounds: bounds(bar.rect) }), |window| {
            window.paint_quad(fill(bounds(bar.rect), hsla(t.color(Part::InactiveModeLineBackground))));
            let text_y = text_y(bar.rect, self.line_height());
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
        let (all, y) = (self.frame.bottom_rect, text_y(self.frame.bottom_rect, self.line_height()));
        let color = self.theme.color(Part::MinibufferForeground);
        window.paint_quad(fill(bounds(all), hsla(self.theme.color(Part::MinibufferBackground))));
        let start = all.x + self.frame.bottom_margin;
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

    fn popup_at_cursor(&self, popup: &Popup, window: &mut Window, cx: &mut App) {
        let Some(caret) = self.geometry.caret_row(&self.frame, &self.metrics) else { return };
        let widest = popup.items.iter().map(|s| self.metrics.width(s)).fold(MIN_POPUP_WIDTH, f32::max);
        let (width, height) = (widest + PADDING * 2., popup.items.len() as f32 * self.line_height());
        let place = self.geometry.popup(&caret, width, height, &self.metrics);
        self.popup_in(popup, place, PADDING, window, cx);
    }

    /// `margin` は、端と文字の間。
    fn popup_in(&self, popup: &Popup, rect: Rect, margin: f32, window: &mut Window, cx: &mut App) {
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
