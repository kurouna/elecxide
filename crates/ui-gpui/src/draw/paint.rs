//! `Frame` を描く。何も決めず、覚えもしない。

use std::borrow::Cow;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use constants::style::RECORDING;
use constants::ui::{BADGE_PADDING, BADGE_RADIUS, BORDER, CURSOR_WIDTH, FAINT, PADDING, QUIET};
use editor::{
    Bottom, CUT, CodeFrame, CursorShape, Frame, Icon, Popup, Rect, Row, Stroke, StrokeKind, TabBar,
    TextMeasure, Tone, Typeface, WindowFrame, WindowId, fit, fit_question,
};
use gpui::{
    App, Bounds, ContentMask, Corners, Hsla, Pixels, RenderImage, ShapedLine, TextAlign,
    TransformationMatrix, Window, fill, point, px, size,
};
use style::{Color, Face, Part, Style, Theme, segments};

use crate::draw::icons;
use crate::draw::measure::{Metrics, Shaper, places};
use crate::layout::geometry::{Geometry, Piece, copy_label, cut_marks, text_y};
use crate::layout::popup::PopupPlace;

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
                self.of(w.typeface()).window(w, &pictures, window, cx);
                bars.mode_line(w, window, cx);
            });
        }
        self.frame.tabs.iter().for_each(|tabs| bars.tabs(tabs, window, cx));
        self.of(Typeface::Field).bottom(window, cx);
    }

    /// 別の書体で描くもの。段の高さも、その書体のものになる。
    fn of(&self, typeface: Typeface<'_>) -> Self {
        Self { metrics: self.metrics.of(typeface), ..self.clone() }
    }

    /// カーソルのそばに出すもの。変換の候補は、打っている所の書体で出す。
    fn floating(&self) -> Option<(Metrics, PopupPlace, Cow<'_, Popup>)> {
        let popup = self.popup.as_ref()?;
        let caret = self.geometry.caret_row(&self.frame, &self.metrics)?;
        let metrics = self.metrics.of(caret.typeface);
        let (place, popup) = self.geometry.popup(&caret, popup, metrics.line_height, &metrics);
        Some((metrics, place, popup))
    }

    /// その場所。
    pub fn floating_rect(&self) -> Option<Rect> {
        self.floating().map(|(_, place, _)| place.rect)
    }

    /// 本文に重ねる候補。
    pub fn popups(&self, window: &mut Window, cx: &mut App) {
        if let Some((place, popup)) = self.geometry.choices(&self.frame) {
            self.of(Typeface::Field).popup(popup, place, window, cx);
        }
        if let Some((metrics, place, popup)) = self.floating() {
            let painter = Self { metrics, ..self.clone() };
            painter.popup(&popup, place, window, cx);
            if popup.is_paged() {
                let count = popup.count();
                let right = place.rect.x + place.rect.width - place.margin;
                let quiet = self.theme.color(Part::Foreground).faded(QUIET);
                let (x, y) = (right - painter.metrics.width(&count), place.row(popup.items.len()).y);
                painter.label(&count, x, y, quiet, window, cx);
            }
        }
    }

    /// 決まった大きさの絵文字。
    pub fn emoji(&self, s: &str, x: f32, y: f32, size: f32, window: &mut Window, cx: &mut App) {
        let shaped = self.metrics.shape_at(px(size), s);
        // 本文の行の高さで組むと、その高さの真ん中に来て、置きたい所からずれる
        let _ = shaped.paint(point(px(x), px(y)), px(size), TextAlign::Left, None, window, cx);
    }

    fn line_height(&self) -> f32 {
        self.metrics.line_height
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
            if w.is_list {
                self.list_ground(w, i, row, window);
            } else if let Some(tint) = row.tint
                && let Some(color) = self.theme.style(tint).background
            {
                window.paint_quad(fill(bounds(self.line(w.rect.x, y, w.rect.width)), hsla(color)));
            }
            if let Some((_, face)) = &row.tail
                && let Some((x, tail)) = self.geometry.tail(w, row, &self.metrics)
            {
                let is_count = row.item.is_some_and(|item| item.is_count);
                let color = self.theme.style(*face).color.filter(|_| !is_count).unwrap_or(foreground);
                self.label(&tail, x, y, color, window, cx);
            }
            let clip @ (text, _) = self.geometry.row_clip(w, row, margin, &self.metrics);
            for mark in cut_marks(w, clip, &self.metrics) {
                self.label(CUT, mark.start, y, quiet, window, cx);
            }
            window.with_content_mask(Some(ContentMask { bounds: bounds(text) }), |window| {
                if w.is_list {
                    self.list_marks(w, i, row, window, cx);
                }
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

    pub(super) fn thumb(&self, w: &WindowFrame, window: &mut Window) {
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
            let mut start = 0;
            let filled = runs.into_iter().filter_map(|(len, style)| {
                let at = start..start + len;
                start = at.end;
                Some((at, style.background?))
            });
            let (ranges, colors): (Vec<_>, Vec<_>) = filled.unzip();
            // 字を飾るだけの段が多いので、要るときだけ求める
            let spans = if ranges.is_empty() { Vec::new() } else { places(&shaped).all_spans(&ranges) };
            for (n, (left, right)) in spans {
                window.paint_quad(fill(bounds(self.line(x + left, y, right - left)), hsla(colors[n])));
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
                    let (x, width) = (at.x - BADGE_PADDING, at.width + BADGE_PADDING * 2.);
                    let chip = self.line(x, y, width);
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
        let place = Rect { y: at.y + ((at.height - at.width) / 2.).round(), height: at.width, ..at };
        self.drawing(icons::of(icon), place, color, window, cx);
    }

    /// 描けなくても、押すことはできる。
    pub(super) fn drawing(
        &self,
        (name, data): icons::Drawing,
        at: Rect,
        color: Color,
        window: &mut Window,
        cx: &App,
    ) {
        let turned = TransformationMatrix::unit();
        let _ = window.paint_svg(bounds(at), name.into(), Some(data), turned, hsla(color), cx);
    }

    fn tabs(&self, bar: &TabBar, window: &mut Window, cx: &mut App) {
        let t = &self.theme;
        let quiet = t.color(Part::InactiveModeLineForeground);
        window.with_content_mask(Some(ContentMask { bounds: bounds(bar.rect) }), |window| {
            window.paint_quad(fill(bounds(bar.rect), hsla(t.color(Part::InactiveModeLineBackground))));
            let text_y = text_y(bar.rect, self.line_height());
            let places = self.geometry.tabs(bar, &self.metrics);
            let marks = self.geometry.more_tabs(bar, &places);
            for (tab, place) in bar.tabs.iter().zip(places) {
                if place.all.x > bar.rect.x + bar.rect.width || place.all.x + place.all.width < bar.rect.x {
                    continue;
                }
                let color = if tab.is_shown { t.color(Part::Foreground) } else { quiet };
                if tab.is_shown {
                    window.paint_quad(fill(bounds(place.all), hsla(t.color(Part::Background))));
                }
                let title = fit(&tab.title, place.title.width, &self.metrics);
                self.label(&title, place.title.x, text_y, color, window, cx);
                let mark = if tab.is_modified { "●" } else { "×" };
                let inset = (place.close.width - self.metrics.width(mark)) / 2.;
                self.label(mark, place.close.x + inset, text_y, quiet, window, cx);
            }
            for (mark, sign) in marks.into_iter().zip(["‹", "›"]) {
                let Some(mark) = mark else { continue };
                window.paint_quad(fill(bounds(mark), hsla(t.color(Part::InactiveModeLineBackground))));
                let x = mark.x + (mark.width - self.metrics.width(sign)) / 2.;
                self.label(sign, x, text_y, t.color(Part::Foreground), window, cx);
            }
        });
    }

    fn bottom(&self, window: &mut Window, cx: &mut App) {
        let (all, y) = (self.frame.bottom_rect, text_y(self.frame.bottom_rect, self.line_height()));
        let color = self.theme.color(Part::MinibufferForeground);
        window.paint_quad(fill(bounds(all), hsla(self.theme.color(Part::MinibufferBackground))));
        let start = all.x + self.frame.bottom_margin;
        match &self.frame.bottom {
            Bottom::Echo(message) => {
                let room = all.width - self.frame.bottom_margin * 2.;
                self.label(&fit_question(message, room, &self.metrics), start, y, color, window, cx);
            }
            Bottom::Prompt { label, input, .. } => {
                let quiet = color.faded(QUIET);
                if let Some((x, count)) = self.geometry.count(&self.frame, &self.metrics) {
                    self.label(count, x, y, quiet, window, cx);
                }
                let prompt = self.theme.style(Face::Prompt).color.unwrap_or(color);
                self.label(label, start, y, prompt, window, cx);
                if let Some((left, notice)) = self.geometry.notice(&self.frame, &self.metrics) {
                    self.label(&notice, left, y, prompt, window, cx);
                }
                let Some(field) = self.geometry.field(&self.frame, &self.metrics) else { return };
                window.with_content_mask(Some(ContentMask { bounds: bounds(field) }), |window| {
                    self.row(input, field.x - input.scroll_x, y, color, window, cx);
                });
            }
        }
    }

    fn popup(&self, popup: &Popup, place: PopupPlace, window: &mut Window, cx: &mut App) {
        let t = &self.theme;
        let (foreground, quiet) = (t.color(Part::Foreground), t.color(Part::Foreground).faded(QUIET));
        window.with_content_mask(Some(ContentMask { bounds: bounds(place.rect) }), |window| {
            window.paint_quad(
                fill(bounds(place.rect), hsla(t.color(Part::PopupBackground)))
                    .border_widths(px(BORDER))
                    .border_color(hsla(t.color(Part::PopupBorder))),
            );
            for (i, row) in place.rows(popup, &self.metrics).into_iter().enumerate() {
                let line = place.row(i);
                if popup.selected == Some(i)
                    && let Some(background) = t.style(Face::Selected).background
                {
                    window.paint_quad(fill(bounds(line), hsla(background)));
                }
                self.label(&row.name.1, row.name.0, line.y, foreground, window, cx);
                for (x, note) in row.about.into_iter().chain(row.tail) {
                    self.label(&note, x, line.y, quiet, window, cx);
                }
            }
        });
    }
}
