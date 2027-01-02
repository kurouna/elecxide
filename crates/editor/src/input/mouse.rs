//! マウスの操作。点を本文の位置に直し、押した単位 (文字・単語・行) で選択を広げる。

use std::ops::Range;
use std::path::PathBuf;

use constants::editing::DRAG_SCROLL_TICK;
use serde_json::json;
use text::Text;

use crate::commands::PANEL_WIDTHS;

use crate::display::place::Place;
use crate::display::{Rows, field_room};
use crate::editor::Editor;
use crate::event::{Action, Request};
use crate::input::dispatch::Step;
use crate::model::doc::Doc;
use crate::model::marks::Span;
use crate::outside::files::OpenPlan;
use crate::outside::host::{Host, TextMeasure};
use crate::window::layout::WindowId;
use crate::window::windows::BorderId;

const UNANSWERED: &str = "C-g to cancel, or answer this first";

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
    /// ペインの外で止めている間、選択を続ける時計。
    tick: Option<Request>,
    /// 最後に引いた点。
    point: (f32, f32),
}

impl Grab {
    fn new(window: WindowId, origin: Span, unit: Unit) -> Self {
        Self { window, origin, unit, tick: None, point: (0., 0.) }
    }
}

/// 見えている所へカーソルを置く。横に送るのはカーソルのある行だけなので、行を移れば、どの行も送っていない。
fn set_cursor_in_place(doc: &mut Doc<'_>, cursor: usize) {
    let line = doc.text().line_of(doc.cursor());
    doc.set_cursor(cursor);
    if doc.text().line_of(doc.cursor()) != line {
        doc.view.scroll_x = 0.;
    }
}

impl Editor {
    /// マウスで別のことを始める。打ちかけのキーと検索は、そこで終える。問いの途中なら何もさせず、そう伝える。
    fn interrupt(&mut self) -> bool {
        self.keyboard.cancel();
        self.notes.echo = None;
        if self.mode.prompt().is_some() {
            self.notice(UNANSWERED);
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
            Action::Expand(line) => {
                self.go_to_cut(line);
                ("show-line-expansion", Vec::new())
            }
            Action::CopyCode(_) => return,
        };
        self.run_named(name, args, host);
    }

    /// 入力欄を押した。
    pub(crate) fn click_field(&mut self, x: f32, measure: &dyn TextMeasure) {
        if self.is_in_macro() {
            // 欄の左端も中身も、次に打つときは違うことがある
            return self.notice("Move with the keys while recording a macro");
        }
        let Some(mb) = self.mode.prompt() else { return };
        let (left, _) = self.field(measure);
        let (rows, cursor) =
            (Rows::new(mb.buffer.text(), self.layout(Place::Field, measure)), mb.view.cursor);
        // 欄の右には、知らせなどが並ぶ。カーソルを置けない所まで動かすと、並びが動く
        let x = (x - left).clamp(0., field_room(&rows)) + mb.view.scroll_x;
        let at = rows.byte_at(&rows.row_at(cursor), cursor, x);
        self.keyboard.cancel();
        self.keyboard.last_command = None;
        self.mode.prompt_mut().into_iter().for_each(|mb| mb.notice = None);
        let mut doc = self.doc();
        doc.clear_mark();
        doc.view.forget_column();
        doc.set_cursor(at);
    }

    /// 落としたファイルを順に開く。最後のものが残って見える。
    pub(crate) fn dropped(&mut self, window: Option<WindowId>, paths: Vec<PathBuf>) {
        if !self.interrupt() {
            return;
        }
        window.into_iter().for_each(|w| self.enter(w));
        let plans = paths.into_iter().map(|path| Step::Open(OpenPlan::here(path)));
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
            if self.is_on_item() {
                self.run_named(name, Vec::new(), host);
            }
            return;
        }
        let mut doc = self.doc();
        if extend {
            let from = doc.view.mark().filter(|_| doc.view.is_mark_active()).unwrap_or(doc.cursor());
            let origin = doc.buffer.span(from..from);
            self.keyboard.grab = Some(Grab::new(window, origin, Unit::Char));
            return self.drag(window, point, host);
        }
        let unit = Unit::of(clicks);
        let origin = unit.around(doc.text(), at);
        doc.clear_mark();
        if !origin.is_empty() {
            doc.set_mark(origin.start);
        }
        doc.view.forget_column();
        set_cursor_in_place(&mut doc, origin.end);
        let origin = doc.buffer.span(origin);
        self.keyboard.grab = Some(Grab::new(window, origin, unit));
    }

    /// 押したまま動かした。ペインの外なら、その向きへ画面も動く。
    pub(crate) fn drag(&mut self, window: WindowId, point: (f32, f32), measure: &dyn TextMeasure) {
        self.select_to(window, point, measure);
        let body = self.body(window);
        let is_inside = (body.x..body.x + body.width).contains(&point.0)
            && (body.y..body.y + body.height).contains(&point.1);
        let last = self.keyboard.grab.as_mut().and_then(|grab| grab.tick.take());
        last.into_iter().for_each(|request| self.cancel(request));
        if !is_inside && self.keyboard.grab.is_some() {
            self.display.reveal = true;
            self.keep_dragging(point);
        }
    }

    /// 動かさずに押し続けている間も、選択を続ける。端まで来て変わらなくなったら、次に動かすまで休む。
    fn keep_dragging(&mut self, point: (f32, f32)) {
        if self.keyboard.grab.is_none() {
            return;
        }
        let tick = self.wait(DRAG_SCROLL_TICK, |e, answer, host| {
            // 離したか、別の所を押した
            let is_current = |grab: &&mut Grab| grab.tick == Some(answer.request);
            let Some(grab) = e.keyboard.grab.as_mut().filter(is_current) else { return };
            grab.tick = None;
            let (window, point) = (grab.window, grab.point);
            let before = e.view().cursor;
            e.select_to(window, point, host);
            if e.view().cursor != before {
                e.display.reveal = true;
                e.keep_dragging(point);
            }
        });
        self.keyboard.grab.iter_mut().for_each(|grab| (grab.tick, grab.point) = (Some(tick), point));
    }

    fn select_to(&mut self, window: WindowId, point: (f32, f32), measure: &dyn TextMeasure) {
        let is_held = |g: &Grab| g.window == window && window == self.windows.focus();
        let Some(grab) = self.keyboard.grab.clone().filter(is_held) else { return };
        let Some(at) = self.text_at(window, point, measure) else { return };
        // 押している間に裏から問いが開いても、動くのは押したペイン
        let Some(mut doc) = self.doc_of(window) else { return };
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
        set_cursor_in_place(&mut doc, cursor);
    }

    /// 点の高さに段がある。最後の行より下なら、無い。
    fn is_on_row(&self, window: WindowId, (_, y): (f32, f32), measure: &dyn TextMeasure) -> bool {
        let Some(view) = self.windows.view(window) else { return false };
        let buffer = &self.buffers[view.buffer];
        let rows = Rows::new(buffer.text(), self.layout(Place::Window(window), measure));
        let top = self.body(window).y + self.edge();
        let down = f64::from((y - top) / self.line_height(buffer)) + view.top.hidden;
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
        let down = f64::from(y / self.line_height(buffer)) + view.top.hidden;
        let (row, _) = rows.walk(&rows.top(&view.top), down.floor() as i64);
        let has_cursor = rows.row_at(view.cursor) == row;
        let x = x - body.x - rows.screen.gutter
            + if has_cursor && !rows.is_wrapping() { view.scroll_x } else { 0. };
        Some(rows.byte_at(&row, view.cursor, x))
    }
}
