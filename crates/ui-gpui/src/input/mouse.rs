//! マウスを、編集器の入力に直す。

use editor::{Action, Axis, Border, Bottom, BufferId, Frame, Input, Pick, Rect, TextMeasure, WindowId};
use gpui::{
    Context, CursorStyle, ExternalPaths, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ScrollDelta, ScrollEvent, TouchPhase, Window,
};

use crate::input::wheel::tab_shift;
use crate::layout::geometry::{Geometry, Hit, Pointer, contains};
use crate::view::EditorView;

/// ボタンを押したまま動かしているもの。
#[derive(Clone, Debug, PartialEq)]
pub enum Drag {
    Select(WindowId),
    Thumb { window: WindowId, grab: f32 },
    Border(Border),
    Tab(BufferId),
}

/// 押したときの、ボタンのほかの様子。
#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub button: MouseButton,
    pub x: f32,
    pub y: f32,
    pub clicks: usize,
    pub has_shift: bool,
}

impl Press {
    /// `hit` を押したら、つかむものと、編集器に渡すもの。
    pub fn on(self, hit: Hit) -> (Option<Drag>, Option<Input>) {
        let Self { x, y, clicks, .. } = self;
        let act = |window, action| (None, Some(Input::Press { window, action }));
        match (self.button, hit) {
            (MouseButton::Left, Hit::Text(id)) => {
                let click = Input::Click { window: id, x, y, extend: self.has_shift, clicks };
                (Some(Drag::Select(id)), Some(click))
            }
            (MouseButton::Left, Hit::Thumb { window, grab }) => (Some(Drag::Thumb { window, grab }), None),
            (MouseButton::Left, Hit::Border(border)) if clicks == 2 => {
                (None, Some(Input::ResetBorder { border: border.id }))
            }
            (MouseButton::Left, Hit::Border(border)) => (Some(Drag::Border(border)), None),
            (MouseButton::Left, Hit::Tab(buffer)) => {
                (Some(Drag::Tab(buffer)), act(None, Action::Show(buffer)).1)
            }
            (MouseButton::Left, Hit::CloseTab(buffer))
            | (MouseButton::Middle, Hit::Tab(buffer) | Hit::CloseTab(buffer)) => {
                act(None, Action::Close(buffer))
            }
            (MouseButton::Left, Hit::Candidate(n)) => (None, Some(Input::Candidate(Pick::Accept(n)))),
            (MouseButton::Left, Hit::Field) => (None, Some(Input::ClickField { x })),
            (MouseButton::Left, Hit::Press { window, action }) => act(Some(window), action),
            (MouseButton::Right, Hit::Text(id)) => act(Some(id), Action::Command(PASTE)),
            _ => (None, None),
        }
    }
}

impl Drag {
    /// 点まで動かしたら、編集器に渡すもの。`is_done` は、ボタンを離したとき。
    pub fn to(
        &self,
        (x, y): (f32, f32),
        is_done: bool,
        frame: &Frame,
        geometry: &Geometry,
        measure: &dyn TextMeasure,
    ) -> Option<Input> {
        Some(match self {
            Self::Border(border) => {
                let at = if border.axis == Axis::Row { x } else { y };
                Input::DragBorder { border: border.id.clone(), at, is_done }
            }
            Self::Select(_) if is_done => Input::Release,
            // 残りは、動かしたときに済んでいる
            _ if is_done => return None,
            Self::Select(id) => Input::Drag { window: *id, x, y },
            Self::Thumb { window, grab } => {
                let pane = frame.windows.iter().find(|w| w.id == *window)?;
                Input::ScrollTo { window: *window, progress: geometry.progress(pane, y, *grab) }
            }
            Self::Tab(buffer) => {
                let bar = frame.tabs.as_ref()?;
                let to = geometry.tab_drop(bar, measure, *buffer, x);
                bar.tabs.get(to).filter(|t| t.buffer != *buffer)?;
                Input::MoveTab { buffer: *buffer, to }
            }
        })
    }
}

/// もう選んである候補か。
fn is_selected(frame: &Frame, n: usize) -> bool {
    matches!(&frame.bottom, Bottom::Prompt { popup, .. } if popup.selected.is_some_and(|s| popup.first + s == n))
}

/// 窓の外のポインタ。
pub(crate) const OUTSIDE: (f32, f32) = (-1., -1.);

/// 右のボタンで貼り付ける。
const PASTE: &str = "yank";

impl EditorView {
    fn hit(&self, (x, y): (f32, f32)) -> Option<Hit> {
        self.geometry().hit(&self.frame, &self.metrics, x, y)
    }

    pub(crate) fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let (x, y) = (e.position.x.into(), e.position.y.into());
        let Some(hit) = self.hit((x, y)) else { return };
        if let (MouseButton::Left, Hit::MoreTabs(by)) = (e.button, &hit) {
            return self.scroll_tabs(*by, window, cx);
        }
        let press = Press { button: e.button, x, y, clicks: e.click_count, has_shift: e.modifiers.shift };
        let (drag, input) = press.on(hit);
        let is_thumb = matches!(drag, Some(Drag::Thumb { .. }));
        self.drag = drag.or(self.drag.take());
        if let Some(input) = input {
            let _ = self.input(input, window, cx);
        } else if is_thumb {
            // つまみの外を押したら、そこまで動く
            self.drag_to(x, y, false, window, cx);
        }
    }

    pub(crate) fn mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.move_pointer((e.position.x.into(), e.position.y.into()), window, cx);
        // 離したことが届いていなくても、押していなければ、そこで終わり
        let is_done = !e.dragging();
        self.drag_to(e.position.x.into(), e.position.y.into(), is_done, window, cx);
        if is_done {
            self.drag = None;
        }
        self.show_pointed(cx);
    }

    /// ポインタの場所を替え、下にあるもので変わる見た目を直す。場所は、ここだけで替える。
    fn move_pointer(&mut self, to: (f32, f32), window: &mut Window, cx: &mut Context<Self>) {
        let code_before = self.pointed_code();
        let old = std::mem::replace(&mut self.pointer, to);
        // 止まっているポインタの下に一覧が出ただけで選ぶと、打った名前と違うものが確定する
        // 何かを引いている間は、通っても押せない
        let hit = self.hit(self.pointer).filter(|_| self.drag.is_none());
        let is_on_button = hit.as_ref().is_some_and(Hit::is_pressable);
        if self.pointer != old
            && let Some(Hit::Candidate(n)) = hit
            && !is_selected(&self.frame, n)
        {
            let _ = self.input(Input::Candidate(Pick::Point(n)), window, cx);
        }
        let code = self.pointed_code();
        if code != code_before {
            self.show_layers(window, cx);
        }
        if code != code_before || is_on_button != self.is_hand {
            cx.notify();
        }
    }

    /// 引いているものを、点まで動かす。`is_done` は、ボタンを離したとき。
    fn drag_to(&mut self, x: f32, y: f32, is_done: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else { return };
        if let Some(input) = drag.to((x, y), is_done, &self.frame, &self.geometry(), &self.metrics) {
            let _ = self.input(input, window, cx);
        }
    }

    pub(crate) fn mouse_up(&mut self, e: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = (e.position.x.into(), e.position.y.into());
        self.drag_to(at.0, at.1, true, window, cx);
        self.drag = None;
        // 引き終えた所がボタンの上なら、動かさなくても手の形にする
        self.move_pointer(at, window, cx);
        self.show_pointed(cx);
    }

    pub(crate) fn wheel(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (x, y): (f32, f32) = (e.position.x.into(), e.position.y.into());
        let under = self.frame.windows.iter().find(|w| contains(w.rect, x, y));
        let line_height = under.map_or(self.metrics.line_height, |w| w.line_height);
        let rows = match e.delta {
            ScrollDelta::Lines(lines) => -lines.y,
            ScrollDelta::Pixels(pixels) => -f32::from(pixels.y) / line_height,
        };
        let is_on_tabs = self.frame.tabs.as_ref().is_some_and(|bar| contains(bar.rect, x, y));
        if is_on_tabs && !e.modifiers.control {
            return self.scroll_tabs(tab_shift(e.delta), window, cx);
        }
        let is_counted = e.modifiers.control || self.geometry().choices(&self.frame).is_some();
        if !is_counted || matches!(e.touch_phase, TouchPhase::Started | TouchPhase::Ended) {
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
        if self.geometry().choices(&self.frame).is_some_and(|(place, _)| contains(place.rect, x, y)) {
            let turn = self.notches.turn(rows);
            if turn != 0 {
                let _ = self.input(Input::Candidate(Pick::Turn(turn.into())), window, cx);
            }
        } else if let Some(id) = self.pane_at(x, y) {
            let _ = self.input(Input::Scroll { window: id, rows: rows.into() }, window, cx);
        }
    }

    /// タブの並びを左へ送る。
    fn scroll_tabs(&mut self, by: f32, window: &mut Window, cx: &mut Context<Self>) {
        let frame = self.frame.clone();
        let Some(bar) = &frame.tabs else { return };
        self.tab_scroll += by;
        self.tab_scroll = self.geometry().tab_scroll(bar, &self.metrics, false);
        self.show_layers(window, cx);
        cx.notify();
    }

    /// ポインタのあるコードのかたまり。
    pub(crate) fn pointed_code(&self) -> Option<(WindowId, usize)> {
        let (x, y) = self.pointer;
        let w = self.frame.windows.iter().find(|w| contains(w.body, x, y))?;
        Some((w.id, self.geometry().code_at(w, x, y)?))
    }

    /// ポインタが窓から出た。Windows では、窓を描き直す知らせだけが来る。
    pub(crate) fn mouse_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.move_pointer(OUTSIDE, window, cx);
        self.show_pointed(cx);
    }

    /// サイドバーの、ポインタの下にあるものを目立たせる。
    pub(crate) fn show_pointed(&self, cx: &mut Context<Self>) {
        let (x, y) = self.pointer;
        let pointed = match self.drag {
            Some(Drag::Thumb { window, .. }) => self.geometry().held(&self.frame, window),
            Some(_) => None,
            None => self.geometry().pointed(&self.frame, x, y),
        };
        self.cursor.update(cx, |layer, cx| layer.point(pointed, self.drag.is_some(), cx));
    }

    /// ポインタが、押せる所にあるか。何かを引いている間は、通っても押せない。
    fn is_on_button(&self) -> bool {
        self.drag.is_none() && self.hit(self.pointer).is_some_and(|hit| hit.is_pressable())
    }

    /// ポインタの形が変わる所。後のものほど手前。
    pub(crate) fn pointers(&mut self) -> Vec<(Rect, CursorStyle)> {
        self.is_hand = self.is_on_button();
        let style = |(rect, pointer)| {
            let style = match pointer {
                Pointer::Plain => CursorStyle::Arrow,
                Pointer::Text => CursorStyle::IBeam,
                Pointer::Row => CursorStyle::ResizeLeftRight,
                Pointer::Column => CursorStyle::ResizeUpDown,
                Pointer::Button => CursorStyle::PointingHand,
            };
            (rect, style)
        };
        self.geometry().pointers(&self.frame, &self.metrics, self.is_hand).into_iter().map(style).collect()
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
