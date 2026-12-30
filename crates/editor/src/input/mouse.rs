//! マウスの操作。点を本文の位置に直し、押した単位 (文字・単語・行) で選択を広げる。

use std::ops::Range;
use std::path::PathBuf;

use serde_json::json;
use text::Text;

use crate::commands::PANEL_WIDTHS;

use crate::display::Rows;
use crate::editor::{Editor, Place};
use crate::event::Action;
use crate::input::dispatch::Step;
use crate::model::marker::Span;
use crate::outside::files::{OpenPlan, OpenUse, Pane};
use crate::outside::host::{Host, TextMeasure};
use crate::window::layout::WindowId;
use crate::window::windows::BorderId;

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
    /// マウスで別のことを始める。打ちかけのキーと検索は、そこで終える。問いの途中なら何もさせない。
    fn interrupt(&mut self) -> bool {
        self.keyboard.cancel();
        self.notes.echo = None;
        if self.mode.prompt().is_some() {
            return false;
        }
        self.finish_mode();
        true
    }

    fn enter(&mut self, window: WindowId) {
        if window != self.windows.focus() {
            self.remember_point();
            self.windows.select(window);
        }
    }

    pub(crate) fn press(&mut self, window: Option<WindowId>, action: Action, host: &mut dyn Host) {
        if !self.interrupt() {
            return;
        }
        self.keyboard.macros.end_sequence();
        if let (Action::CopyCode(code), Some(view)) = (&action, window.and_then(|w| self.windows.view(w))) {
            // 写すだけなので、選んでいるペインを変えない
            return self.copy_code(view.buffer, *code, host);
        }
        window.into_iter().for_each(|w| self.enter(w));
        let (name, args) = match action {
            Action::Show(id) => return self.show_buffer(id),
            Action::Close(id) => {
                let Some(buffer) = self.buffers.get(id) else { return };
                ("kill-buffer", vec![buffer.name.clone()])
            }
            Action::Command(name) => (name, Vec::new()),
            Action::Follow(at) => {
                self.doc().set_cursor(at);
                return self.follow_link(at, host).unwrap_or_else(|reason| self.fail(reason));
            }
            Action::CopyCode(_) => return,
        };
        if let Some(spec) = self.catalog.get(name) {
            self.run(spec, None, args, host);
        }
    }

    /// 落としたファイルを順に開く。最後のものが残って見える。
    pub(crate) fn dropped(&mut self, window: Option<WindowId>, paths: Vec<PathBuf>) {
        if !self.interrupt() {
            return;
        }
        window.into_iter().for_each(|w| self.enter(w));
        let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None };
        let plans = paths.into_iter().map(|path| Step::Open(OpenPlan { path, usage: usage.clone() }));
        self.keyboard.steps.extend(plans);
    }

    pub(crate) fn move_border(&mut self, id: &BorderId, at: Option<f32>, is_done: bool) {
        // 数でない所へ動かすと、大きさが決まらなくなる
        if at.is_some_and(|at| !at.is_finite()) {
            return;
        }
        self.windows.move_border(id, self.window_area(), self.header_height(), at);
        if is_done && matches!(id, BorderId::Dock(_)) {
            self.remember_state(PANEL_WIDTHS, json!(self.windows.dock_shares()));
        }
    }

    pub(crate) fn click(
        &mut self,
        window: WindowId,
        point: (f32, f32),
        extend: bool,
        clicks: usize,
        host: &mut dyn Host,
    ) {
        if !self.interrupt() {
            return;
        }
        let Some(at) = self.text_at(window, point, host) else { return };
        self.enter(window);
        self.keyboard.last_command = None;
        if self.windows.focused_dock().is_some() {
            if !self.is_on_row(window, point, host) {
                return;
            }
            let mut doc = self.doc();
            doc.clear_mark();
            doc.set_cursor(at);
            // 開け閉めの印を押したら、行は選ばずに開け閉めだけをする
            let start = self.buffer().text().line_range(self.buffer().text().line_of(at)).start;
            let is_mark = self.item_here().is_some_and(|item| at - start < item.mark_end());
            let name = if is_mark { "panel-toggle-fold" } else { "listing-visit" };
            if self.is_on_item()
                && let Some(visit) = self.catalog.get(name)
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
        let Some(view) = self.windows.view(window) else { return false };
        let text = self.buffers[view.buffer].text();
        let rows = Rows::new(text, self.layout(Place::Window(window), measure));
        let top = self.body(window).y + self.edge();
        let down = f64::from((y - top) / self.display.viewport.line_height) + view.top.hidden;
        let steps = down.floor() as i64;
        rows.walk(&rows.top(&view.top), steps).1 == steps
    }

    /// 点にある本文の位置。ペインの外なら、その向きにある段の位置。
    fn text_at(&self, window: WindowId, (x, y): (f32, f32), measure: &dyn TextMeasure) -> Option<usize> {
        let view = self.windows.view(window)?;
        let body = self.body(window);
        let buffer = &self.buffers[view.buffer];
        let rows = Rows::new(buffer.text(), self.layout(Place::Window(window), measure));
        // 上の余白は、最初の段の続きと見なす
        let y = if y >= body.y { (y - body.y - self.edge()).max(0.) } else { y - body.y };
        let down = f64::from(y / self.display.viewport.line_height) + view.top.hidden;
        let (row, _) = rows.walk(&rows.top(&view.top), down.floor() as i64);
        let has_cursor = rows.row_at(view.cursor) == row;
        let x = x - body.x - rows.screen.gutter + if has_cursor { view.scroll_x } else { 0. };
        Some(rows.byte_at(&row, view.cursor, x))
    }
}
