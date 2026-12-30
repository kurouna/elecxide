//! マウスの操作。点を本文の位置に直し、押した単位 (文字・単語・行) で選択を広げる。

use std::ops::Range;

use text::Text;

use crate::display::Rows;
use crate::editor::{Editor, Place};
use crate::host::{Host, TextMeasure};
use crate::model::marker::Span;
use crate::window::layout::WindowId;

#[derive(Clone, Copy, Debug)]
enum Unit {
    Char,
    Word,
    Line,
}

impl Unit {
    fn of(clicks: usize) -> Self {
        match clicks {
            0 | 1 => Self::Char,
            2 => Self::Word,
            _ => Self::Line,
        }
    }

    fn around(self, text: &Text, at: usize) -> Range<usize> {
        match self {
            Self::Char => at..at,
            Self::Word => text.word_range_at(at),
            Self::Line => {
                let line = text.line_range(text.line_of(at));
                line.start..text.next_grapheme(line.end).unwrap_or(line.end)
            }
        }
    }
}

/// 押している間の選択。`origin` は必ず含む。
#[derive(Clone, Debug)]
pub(crate) struct Grab {
    window: WindowId,
    origin: Span,
    unit: Unit,
}

impl Editor {
    pub(crate) fn click(
        &mut self,
        window: WindowId,
        point: (f32, f32),
        extend: bool,
        clicks: usize,
        host: &mut dyn Host,
    ) {
        self.keyboard.cancel();
        self.notes.echo = None;
        if self.mode.prompt().is_some() {
            return;
        }
        self.finish_mode();
        let Some(at) = self.text_at(window, point, host) else { return };
        if window != self.windows.focus() {
            self.remember_point();
            self.windows.select(window);
        }
        self.keyboard.last_command = None;
        if self.windows.focused_dock().is_some() {
            if !self.is_on_row(window, point, host) {
                return;
            }
            let mut doc = self.doc();
            doc.clear_mark();
            doc.set_cursor(at);
            if self.is_on_item()
                && let Some(visit) = self.catalog.get("listing-visit")
            {
                self.run(visit, None, Vec::new(), host);
            }
            return;
        }
        let mut doc = self.doc();
        if extend {
            let from = doc.view.mark().filter(|_| doc.view.is_mark_active()).unwrap_or(doc.cursor());
            let origin = doc.buffer.span(from..from);
            self.keyboard.grab = Some(Grab { window, origin, unit: Unit::Char });
            return self.drag(window, point, host);
        }
        let unit = Unit::of(clicks);
        let origin = unit.around(doc.text(), at);
        doc.clear_mark();
        if !origin.is_empty() {
            doc.set_mark(origin.start);
        }
        doc.set_cursor(origin.end);
        let origin = doc.buffer.span(origin);
        self.keyboard.grab = Some(Grab { window, origin, unit });
    }

    /// 押したまま動かした。ペインの外なら、その向きへ画面も動く。
    pub(crate) fn drag(&mut self, window: WindowId, point: (f32, f32), measure: &dyn TextMeasure) {
        let Some(grab) = self.keyboard.grab.clone().filter(|g| g.window == window) else { return };
        let Some(at) = self.text_at(window, point, measure) else { return };
        let mut doc = self.doc();
        let here = grab.unit.around(doc.text(), at);
        let origin = grab.origin.range();
        let (mark, cursor) = if here.start < origin.start {
            (origin.end, here.start)
        } else {
            (origin.start, here.end.max(origin.end))
        };
        if mark == cursor {
            doc.clear_mark();
        } else if doc.view.is_mark_active() {
            doc.view.mark = Some(mark);
        } else {
            doc.set_mark(mark);
        }
        doc.set_cursor(cursor);
    }

    /// 点の高さに段がある。最後の行より下なら、無い。
    fn is_on_row(&self, window: WindowId, (_, y): (f32, f32), measure: &dyn TextMeasure) -> bool {
        let rects = self.windows.rects(self.window_area());
        let Some((_, rect)) = rects.iter().find(|(id, _)| *id == window) else { return false };
        let Some(view) = self.windows.view(window) else { return false };
        let text = self.buffers[view.buffer].text();
        let rows = Rows::new(text, self.layout(Place::Window(window), measure));
        let down = f64::from((y - rect.y) / self.display.viewport.line_height) + view.top.hidden;
        let steps = down.floor() as i64;
        rows.walk(&rows.top(&view.top), steps).1 == steps
    }

    /// 点にある本文の位置。ペインの外なら、その向きにある段の位置。
    fn text_at(&self, window: WindowId, (x, y): (f32, f32), measure: &dyn TextMeasure) -> Option<usize> {
        let rects = self.windows.rects(self.window_area());
        let (_, rect) = rects.iter().find(|(id, _)| *id == window)?;
        let view = self.windows.view(window)?;
        let buffer = &self.buffers[view.buffer];
        let rows = Rows::new(buffer.text(), self.layout(Place::Window(window), measure));
        let down = f64::from((y - rect.y) / self.display.viewport.line_height) + view.top.hidden;
        let (row, _) = rows.walk(&rows.top(&view.top), down.floor() as i64);
        let has_cursor = rows.row_at(view.cursor) == row;
        let x = x - rect.x - rows.screen.gutter + if has_cursor { view.scroll_x } else { 0. };
        Some(rows.byte_at(&row, view.cursor, x))
    }
}
