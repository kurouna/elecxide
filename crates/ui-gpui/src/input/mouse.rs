//! マウスを、編集器の入力に直す。

use editor::{Action, Axis, Border, BufferId, Input, Rect, WindowId};
use gpui::{
    Context, CursorStyle, ExternalPaths, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ScrollDelta, ScrollEvent, TouchPhase, Window,
};

use crate::layout::geometry::{Hit, contains};
use crate::view::EditorView;

/// ボタンを押したまま動かしているもの。
#[derive(Clone)]
pub(crate) enum Drag {
    Select(WindowId),
    Thumb { window: WindowId, grab: f32 },
    Border(Border),
    Tab(BufferId),
}

/// 右のボタンで貼り付ける。
const PASTE: &str = "yank";

impl EditorView {
    pub(crate) fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let (x, y) = (e.position.x.into(), e.position.y.into());
        let Some(hit) = self.geometry().hit(&self.frame, &self.metrics, x, y) else { return };
        let input = match (e.button, hit) {
            (MouseButton::Left, Hit::Text(id)) => {
                self.drag = Some(Drag::Select(id));
                Input::Click { window: id, x, y, extend: e.modifiers.shift, clicks: e.click_count }
            }
            (MouseButton::Left, Hit::Thumb { window: id, grab }) => {
                self.drag = Some(Drag::Thumb { window: id, grab });
                return self.drag_to(x, y, false, window, cx);
            }
            (MouseButton::Left, Hit::Border(border)) if e.click_count == 2 => {
                Input::ResetBorder { border: border.id }
            }
            (MouseButton::Left, Hit::Border(border)) => return self.drag = Some(Drag::Border(border)),
            (MouseButton::Left, Hit::Tab(buffer)) => {
                self.drag = Some(Drag::Tab(buffer));
                Input::Press { window: None, action: Action::Show(buffer) }
            }
            (MouseButton::Left, Hit::CloseTab(buffer))
            | (MouseButton::Middle, Hit::Tab(buffer) | Hit::CloseTab(buffer)) => {
                Input::Press { window: None, action: Action::Close(buffer) }
            }
            (MouseButton::Left, Hit::Press { window: id, action }) => {
                Input::Press { window: Some(id), action }
            }
            (MouseButton::Right, Hit::Text(id)) => {
                Input::Press { window: Some(id), action: Action::Command(PASTE) }
            }
            _ => return,
        };
        let _ = self.input(input, window, cx);
    }

    pub(crate) fn mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let before = (self.pointed_code(), self.is_on_button());
        self.pointer = (e.position.x.into(), e.position.y.into());
        if (self.pointed_code(), self.is_on_button()) != before {
            self.show_layers(window, cx);
            cx.notify();
        }
        // 離したことが届いていなくても、押していなければ、そこで終わり
        let is_done = !e.dragging();
        self.drag_to(e.position.x.into(), e.position.y.into(), is_done, window, cx);
        if is_done {
            self.drag = None;
        }
    }

    /// 引いているものを、点まで動かす。`is_done` は、ボタンを離したとき。
    fn drag_to(&mut self, x: f32, y: f32, is_done: bool, window: &mut Window, cx: &mut Context<Self>) {
        let frame = self.frame.clone();
        let input = match &self.drag {
            Some(Drag::Border(border)) => {
                let at = if border.axis == Axis::Row { x } else { y };
                Input::DragBorder { border: border.id.clone(), at, is_done }
            }
            Some(Drag::Select(_)) if is_done => Input::Release,
            // 残りは、動かしたときに済んでいる
            _ if is_done => return,
            Some(Drag::Select(id)) => Input::Drag { window: *id, x, y },
            Some(Drag::Thumb { window: id, grab }) => {
                let Some(pane) = frame.windows.iter().find(|w| w.id == *id) else { return };
                Input::ScrollTo { window: *id, progress: self.geometry().progress(pane, y, *grab) }
            }
            Some(Drag::Tab(buffer)) => {
                let Some(bar) = &frame.tabs else { return };
                let to = self.geometry().tab_drop(bar, &self.metrics, *buffer, x);
                if bar.tabs.get(to).is_none_or(|t| t.buffer == *buffer) {
                    return;
                }
                Input::MoveTab { buffer: *buffer, to }
            }
            None => return,
        };
        let _ = self.input(input, window, cx);
    }

    pub(crate) fn mouse_up(&mut self, e: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.drag_to(e.position.x.into(), e.position.y.into(), true, window, cx);
        self.drag = None;
    }

    pub(crate) fn wheel(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let rows = match e.delta {
            ScrollDelta::Lines(lines) => -lines.y,
            ScrollDelta::Pixels(pixels) => -f32::from(pixels.y) / self.metrics.line_height,
        };
        if !e.modifiers.control || matches!(e.touch_phase, TouchPhase::Started | TouchPhase::Ended) {
            self.notches.rest();
        }
        if rows == 0. {
            return;
        }
        if e.modifiers.control {
            let command = match self.notches.turn(rows) {
                0 => return,
                ..0 => "text-scale-increase",
                _ => "text-scale-decrease",
            };
            let press = Input::Press { window: None, action: Action::Command(command) };
            let _ = self.input(press, window, cx);
            return;
        }
        let (x, y): (f32, f32) = (e.position.x.into(), e.position.y.into());
        let frame = self.frame.clone();
        if let Some(bar) = frame.tabs.as_ref().filter(|bar| contains(bar.rect, x, y)) {
            self.tab_scroll += rows * self.metrics.line_height;
            self.tab_scroll = self.geometry().tab_scroll(bar, &self.metrics, false);
            self.show_layers(window, cx);
        } else if let Some(id) = self.pane_at(x, y) {
            let _ = self.input(Input::Scroll { window: id, rows: rows.into() }, window, cx);
        }
    }

    /// ポインタのあるコードのかたまり。
    pub(crate) fn pointed_code(&self) -> Option<(WindowId, usize)> {
        let (x, y) = self.pointer;
        let w = self.frame.windows.iter().find(|w| contains(w.body, x, y))?;
        Some((w.id, self.geometry().code_at(w, x, y)?))
    }

    /// ポインタが、押せる所にあるか。
    fn is_on_button(&self) -> bool {
        let (x, y) = self.pointer;
        self.geometry().hit(&self.frame, &self.metrics, x, y).is_some_and(|hit| hit.is_pressable())
    }

    /// ポインタの形が変わる所。後のものほど手前。
    pub(crate) fn pointers(&self) -> Vec<(Rect, CursorStyle)> {
        let geometry = self.geometry();
        let text = self.frame.windows.iter().filter(|w| !w.is_panel).map(|w| {
            let body = w.body;
            (Rect { width: (body.width - w.right).max(0.), ..body }, CursorStyle::IBeam)
        });
        let borders = self.frame.borders.iter().map(|b| {
            let is_row = b.axis == Axis::Row;
            (geometry.grip(b), if is_row { CursorStyle::ResizeLeftRight } else { CursorStyle::ResizeUpDown })
        });
        // 押せる所は文字の並びで決まるので、並べずに、今いる所だけを見る。動いて出入りすれば、描き直す
        let whole = Rect { x: 0., y: 0., width: geometry.width, height: geometry.height };
        let button = self.is_on_button().then_some((whole, CursorStyle::PointingHand));
        text.chain(borders).chain(button).collect()
    }

    fn pane_at(&self, x: f32, y: f32) -> Option<WindowId> {
        self.frame.windows.iter().find(|w| contains(w.rect, x, y)).map(|w| w.id)
    }

    pub(crate) fn dropped(&mut self, files: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let at = window.mouse_position();
        let pane = self.pane_at(at.x.into(), at.y.into());
        let _ = self.input(Input::Drop { window: pane, paths: files.paths().to_vec() }, window, cx);
    }
}
