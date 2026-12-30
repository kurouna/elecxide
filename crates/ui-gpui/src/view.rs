use std::rc::Rc;

use constants::ui::{LINE_HEIGHT, WINDOW_TITLE};
use editor::{Frame, Handled, Host, HostEvent, Input, WindowId};
use futures_channel::mpsc::UnboundedReceiver;
use futures_util::StreamExt as _;
use gpui::{
    Context, FocusHandle, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Render, ScrollDelta, ScrollEvent, Size, Window, canvas, div, prelude::*, size,
};
use host::{Request, Session, Theme};

use crate::geometry::{Geometry, Hit};
use crate::keys;
use crate::measure::{Metrics, UiHost};
use crate::paint::Painter;

/// ボタンを押したまま動かしているもの。
#[derive(Clone, Copy)]
enum Drag {
    Select(WindowId),
    Thumb { window: WindowId, grab: f32 },
}

pub(crate) struct EditorView {
    pub(crate) session: Session,
    focus: FocusHandle,
    pub(crate) metrics: Metrics,
    theme: Rc<Theme>,
    size: Size<Pixels>,
    /// いつも今の状態のもの。状態を変えたら `update` が作り直す。
    pub(crate) frame: Rc<Frame>,
    title: String,
    drag: Option<Drag>,
}

impl EditorView {
    pub fn new(
        session: Session,
        mut woken: UnboundedReceiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = session.settings();
        let mut families = settings.fonts.clone();
        families.extend(platform::FONTS.iter().map(|f| (*f).to_owned()));
        let line_height = (settings.font_size * LINE_HEIGHT).round();
        let tab_width = settings.options.tab_width;
        let installed = cx.text_system().all_font_names();
        families.retain(|f| installed.binary_search(f).is_ok());
        let metrics =
            Metrics::new(window.text_system().clone(), &families, settings.font_size, line_height, tab_width);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        cx.spawn_in(window, async move |this, cx| {
            while woken.next().await.is_some() {
                let polled = this.update_in(cx, |view, window, cx| view.update(window, cx, Session::poll));
                if polled.is_err() {
                    return;
                }
            }
        })
        .detach();
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            // 閉じてよいかは編集器が決め、よければ `Request::Quit` を出す
            let asked = this.update(cx, |view, cx| {
                let _ = view.input(Input::Host(HostEvent::CloseRequested), window, cx);
            });
            asked.is_err()
        });
        Self {
            theme: Rc::new(session.theme().clone()),
            frame: Rc::new(session.frame(&metrics)),
            session,
            focus,
            metrics,
            size: size(gpui::px(0.), gpui::px(0.)),
            title: String::new(),
            drag: None,
        }
    }

    pub(crate) fn geometry(&self) -> Geometry {
        Geometry { height: self.size.height.into(), line_height: self.metrics.line_height }
    }

    /// 状態を変えるただ 1 つの道。変えた後の表示を作り、すぐに描かせる。
    fn update<R>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Session, &mut dyn Host) -> R,
    ) -> R {
        let result = change(&mut self.session, &mut UiHost { metrics: &self.metrics, cx });
        for request in self.session.take_requests() {
            match request {
                Request::ToggleOsInputMethod => platform::toggle_ime(window),
                Request::Quit => {
                    self.session.shut_down();
                    cx.quit();
                }
            }
        }
        self.metrics.set_tab_width(self.session.editor().options().tab_width);
        self.frame = Rc::new(self.session.frame(&self.metrics));
        let title = self.title();
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
        cx.notify();
        platform::request_redraw(window);
        result
    }

    pub(crate) fn input(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) -> Handled {
        self.update(window, cx, |session, host| session.handle(input, host))
    }

    fn title(&self) -> String {
        let buffer = self.session.editor().buffer();
        let modified = if buffer.is_modified() { "*" } else { "" };
        format!("{modified}{} - {WINDOW_TITLE}", buffer.name)
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chord) = keys::chord(&e.keystroke).filter(|_| !e.prefer_character_input) else { return };
        if self.input(Input::Key(chord), window, cx) == Handled::No {
            // OS に文字の入力を任せる。ただし IME を外している間は、文字が届かない
            if self.session.accepts_os_input_method() {
                return;
            }
            if let Some(c) = chord.printable() {
                let _ = self.input(Input::Text(c.into()), window, cx);
            }
        }
        cx.stop_propagation();
    }

    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let (x, y) = (e.position.x.into(), e.position.y.into());
        match self.geometry().hit(&self.frame, x, y, &self.metrics) {
            Some(Hit::Text { window: id, line, byte }) => {
                self.drag = Some(Drag::Select(id));
                let extend = e.modifiers.shift;
                let click = Input::Click { window: id, line, byte, extend, clicks: e.click_count };
                let _ = self.input(click, window, cx);
            }
            Some(Hit::Thumb { window: id, grab }) => {
                self.drag = Some(Drag::Thumb { window: id, grab });
                self.drag_to(x, y, window, cx);
            }
            None => {}
        }
    }

    fn mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.dragging() {
            self.drag_to(e.position.x.into(), e.position.y.into(), window, cx);
        } else {
            self.drag = None;
        }
    }

    fn drag_to(&mut self, x: f32, y: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag else { return };
        let (Drag::Select(id) | Drag::Thumb { window: id, .. }) = drag;
        let frame = self.frame.clone();
        let Some(pane) = frame.windows.iter().find(|w| w.id == id) else { return };
        let input = match drag {
            Drag::Thumb { grab, .. } => {
                Input::ScrollTo { window: id, progress: self.geometry().progress(pane, y, grab) }
            }
            Drag::Select(_) => match self.geometry().text_at(pane, x, y, &self.metrics) {
                Some(Hit::Text { line, byte, .. }) => {
                    Input::Click { window: id, line, byte, extend: true, clicks: 1 }
                }
                _ => return,
            },
        };
        let _ = self.input(input, window, cx);
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.drag = None;
    }

    fn wheel(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let rows = match e.delta {
            ScrollDelta::Lines(lines) => -lines.y,
            ScrollDelta::Pixels(pixels) => -f32::from(pixels.y) / self.metrics.line_height,
        };
        let (x, y): (f32, f32) = (e.position.x.into(), e.position.y.into());
        let under = self.frame.windows.iter().find(|w| {
            let r = w.rect;
            x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
        });
        if let Some(id) = under.map(|w| w.id).filter(|_| rows != 0.) {
            let _ = self.input(Input::Scroll { window: id, rows: rows.into() }, window, cx);
        }
    }
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.viewport_size() != self.size {
            self.size = window.viewport_size();
            let (width, height) = (self.size.width.into(), self.size.height.into());
            let line_height = self.metrics.line_height;
            let resize = Input::Resize { width, height, line_height };
            let _ = self.session.handle(resize, &mut UiHost { metrics: &self.metrics, cx });
            self.frame = Rc::new(self.session.frame(&self.metrics));
        }
        let painter = Painter {
            frame: self.frame.clone(),
            theme: self.theme.clone(),
            metrics: self.metrics.clone(),
            geometry: self.geometry(),
            width: self.size.width.into(),
            preedit_popup: self.session.editor().preedit_popup(),
        };
        let (view, focus) = (cx.entity(), self.focus.clone());
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::wheel))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        window.handle_input(&focus, gpui::ElementInputHandler::new(bounds, view), cx);
                        painter.paint(window, cx);
                    },
                )
                .size_full(),
            )
    }
}
