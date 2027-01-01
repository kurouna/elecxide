//! 本文を見せる所の場所と、そこに並べる材料。

use crate::editor::Editor;
use std::rc::Rc;

use constants::preview::MAX_COLUMNS;
use document::Form;
use style::Face;
use text::Wrap;

use crate::display::form::fit_pictures;
use crate::display::{Inline, Layout, Screen};
use crate::model::buffer::{Buffer, BufferKind};
use crate::model::marks::blocks::{BlockRow, Blocks, Side};
use crate::model::view::View;
use crate::outside::host::{Measure, TextMeasure, Typeface};
use crate::window::layout::{Rect, WindowId};

impl Editor {
    /// いちばん下の、エコー行とミニバッファ。
    pub(crate) fn bottom_rect(&self) -> Rect {
        let v = self.display.viewport;
        let height = v.sizes.bottom;
        Rect { x: 0., y: v.height - height, width: v.width, height }
    }

    /// ペインを並べる範囲。いちばん下の行を除いた残り。
    pub(crate) fn window_area(&self) -> Rect {
        let bottom = self.bottom_rect();
        Rect { x: 0., y: 0., width: bottom.width, height: bottom.y.max(self.display.viewport.line_height) }
    }

    /// タブの帯の高さ。出していなければ 0。
    pub(crate) fn header_height(&self) -> f32 {
        if self.settings().show_file_tabs { self.display.viewport.sizes.tabs } else { 0. }
    }

    pub(crate) fn rects(&self) -> Vec<(WindowId, Rect)> {
        self.windows.rects(self.window_area(), self.header_height())
    }

    /// ペインのうち、本文の段が並ぶ所。
    ///
    /// モードラインは下に置く。サイドバーは縦に積むので、下に置くと次のサイドバーの題に見える。だから上に置く。
    pub(crate) fn body(&self, window: WindowId) -> Rect {
        let line = self.display.viewport.sizes.mode_line;
        let rect =
            self.rects().into_iter().find(|(id, _)| *id == window).map_or_else(Rect::default, |(_, r)| r);
        let is_panel =
            self.windows.view(window).is_some_and(|v| self.buffers[v.buffer].kind == BufferKind::Panel);
        let y = if is_panel { rect.y + line } else { rect.y };
        Rect { y, height: (rect.height - line).max(0.), ..rect }
    }

    /// 段の高さ。
    pub(crate) fn line_height(&self, buffer: &Buffer) -> f32 {
        let v = self.display.viewport;
        if buffer.is_panel_list() { v.sizes.list_line } else { v.line_height }
    }

    /// 本文の上と下の余白。
    pub(crate) fn edge(&self) -> f32 {
        self.display.viewport.sizes.text_edge
    }

    /// 文字を打つ所。
    pub(crate) fn input_place(&self) -> Place {
        if self.mode.prompt().is_some() { Place::Field } else { Place::Window(self.windows.focus()) }
    }

    /// 本文を段に並べる材料。
    pub(crate) fn layout<'a>(&self, place: Place, measure: &'a dyn TextMeasure) -> Layout<'a> {
        let window = match place {
            Place::Window(window) => window,
            Place::Field => self.windows.focus(),
        };
        self.layout_of(
            place,
            window,
            self.windows.view(window).unwrap_or(self.windows.focused_view()),
            measure,
        )
    }

    /// 描いているとおりに並べる材料。
    pub(crate) fn layout_seen<'a>(
        &self,
        window: WindowId,
        measure: &'a dyn TextMeasure,
    ) -> Option<Layout<'a>> {
        Some(self.layout_of(Place::Window(window), window, self.seen(window)?, measure))
    }

    fn layout_of<'a>(
        &self,
        place: Place,
        window: WindowId,
        view: &View,
        measure: &'a dyn TextMeasure,
    ) -> Layout<'a> {
        let body = self.body(window);
        let buffer = &self.buffers[view.buffer];
        let field = self.field(measure);
        let typeface = match place {
            Place::Field => Typeface::Field,
            Place::Window(_) if buffer.is_panel_list() => Typeface::List,
            Place::Window(_) => Typeface::Text(&buffer.fonts),
        };
        let measure = Measure::new(measure, typeface);
        let form = buffer.form().filter(|_| place != Place::Field);
        let mut gutter = self.gutter(buffer, view, &*measure);
        let mut width = body.width - gutter - self.right_margin(&*measure);
        if form.is_some() {
            let most = MAX_COLUMNS * measure.advance("0");
            // 半端な所に置くと、文字がにじむ
            gutter += ((width - most).max(0.) / 2.).floor();
            width = width.min(most);
        }
        // 折り返すと桁がそろわないので、矩形を選ぶ間は折り返さない
        // 比べている間も、左右の行がずれるので折り返さない
        let is_aligned = view.is_rectangle() || view.line_marks.is_some();
        let wrap = if place == Place::Field || is_aligned || buffer.is_panel_list() {
            None
        } else if buffer.visual_line || form.is_some() {
            Some(Wrap::Word)
        } else {
            (!buffer.truncate_lines.unwrap_or(!self.settings().line_wrapping)).then_some(Wrap::Char)
        };
        let (edge, line_height) = (self.edge(), self.line_height(buffer));
        let screen = Screen {
            rows: ((body.height - edge * 2.) / line_height).max(1.),
            edge: edge / line_height,
            gutter,
            width: if place == Place::Field { field.1 } else { width },
            wrap,
            tab_width: self.settings().tab_width,
        };
        let column = measure.advance("0");
        let fit = |form: &Rc<Form>| fit_pictures(form, column, &screen, line_height);
        let pictures = form.map(fit).unwrap_or_default();
        let blocks = match place {
            Place::Field => Rc::default(),
            Place::Window(_) if pictures.is_empty() => view.added.placed(buffer),
            // 絵の 2 段目からは、本文に無い段
            Place::Window(_) => Rc::new(Blocks::new(pictures.iter().map(|p| {
                let rows = vec![BlockRow::default(); p.rows - 1];
                (p.line, Side::Below, rows.into())
            }))),
        };
        Layout {
            measure,
            screen,
            inlines: self.inlines(place, view.cursor),
            blocks,
            form: form.cloned(),
            pictures,
        }
    }

    /// 本文に差し込んで見せる文字。
    fn inlines(&self, place: Place, cursor: usize) -> Vec<Inline> {
        let preedit = &self.keyboard.preedit;
        if place != self.input_place() {
            return Vec::new();
        }
        if let Some(rest) = self.suggestion() {
            let spans = vec![(0..rest.len(), Face::Suggestion)];
            return vec![Inline { at: cursor, over: 0, text: rest.into(), spans, caret: None }];
        }
        if preedit.text.is_empty() {
            return Vec::new();
        }
        let len = preedit.text.len();
        let target = preedit.target.clone();
        let caret = target.as_ref().map_or(len, |t| t.start);
        let spans = [(0..len, Face::Preedit)].into_iter().chain(target.map(|t| (t, Face::PreeditTarget)));
        let at = self.mode.prompt().map_or(cursor, |mb| mb.view.cursor);
        let over = match &self.keyboard.rewrite {
            Some(rewrite) => self.rewritten(rewrite).map_or(0, |range| range.len()),
            None => 0,
        };
        vec![Inline { at, over, text: preedit.text.clone(), spans: spans.collect(), caret: Some(caret) }]
    }

    /// ペインに、本文に無い段を足して見せる。同じ `owner` が前に足したものは消える。
    pub fn set_blocks(&mut self, window: WindowId, owner: &'static str, blocks: Vec<Block>) {
        let Some(view) = self.windows.view_mut(window) else { return };
        let Some(buffer) = self.buffers.get_mut(view.buffer) else { return };
        let place = |b: Block| {
            let start = buffer.text().line_start(b.line.min(buffer.text().line_count() - 1));
            (buffer.marker(start), b.side, b.rows.into())
        };
        view.added.replace(owner, blocks.into_iter().map(place));
    }
}

/// 本文を見せる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Window(WindowId),
    /// ミニバッファの入力欄。
    Field,
}

/// 行の前か後ろに足す段。
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// 0 から始まる行の番号。
    pub line: usize,
    pub side: Side,
    pub rows: Vec<BlockRow>,
}
