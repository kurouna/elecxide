use std::rc::Rc;

use constants::ui::{SCROLLBAR_WIDTH, WINDOW_TITLE};
use editor::{
    Action, Axis, Border, BufferId, Frame, Handled, Host, HostEvent, Input, Rect, TabBar, WindowId,
};
use futures_channel::mpsc::UnboundedReceiver;
use futures_util::StreamExt as _;
use gpui::{
    Context, CursorStyle, Entity, ExternalPaths, FocusHandle, HitboxBehavior, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, Role, ScrollDelta,
    ScrollEvent, Size, StyleRefinement, Window, canvas, div, prelude::*, size,
};
use host::{Request, Session};
use settings::Settings;
use style::{Part, Theme};

use crate::geometry::{Geometry, Hit, contains};
use crate::keys;
use crate::layers::{CursorLayer, TextLayer};
use crate::measure::{Metrics, UiHost};
use crate::paint::{Painter, bounds};
use crate::speech::{Notice, Speech};

/// ボタンを押したまま動かしているもの。
#[derive(Clone)]
enum Drag {
    Select(WindowId),
    Thumb { window: WindowId, grab: f32 },
    Border(Border),
    Tab(BufferId),
}

pub(crate) struct EditorView {
    pub(crate) session: Session,
    focus: FocusHandle,
    pub(crate) metrics: Metrics,
    theme: Rc<Theme>,
    size: Size<Pixels>,
    /// 今の見た目を作った設定。
    shown_by: Settings,
    installed_fonts: Rc<[String]>,
    /// いつも今の状態のもの。状態を変えたら `update` が作り直す。
    pub(crate) frame: Rc<Frame>,
    text: Entity<TextLayer>,
    cursor: Entity<CursorLayer>,
    title: String,
    drag: Option<Drag>,
    /// タブの並びを左へずらす幅。
    tab_scroll: f32,
}

impl EditorView {
    pub fn new(
        mut session: Session,
        mut woken: UnboundedReceiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = session.editor().settings().clone();
        let installed_fonts: Rc<[String]> = cx.text_system().all_font_names().into();
        let metrics = Metrics::new(window.text_system().clone(), installed_fonts.clone(), &settings);
        let theme = settings.theme();
        color_title_bar(&theme, window);
        let fonts = Input::Host(HostEvent::Fonts(installed_fonts.to_vec()));
        let _ = session.handle(fonts, &mut UiHost { metrics: &metrics, cx });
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
        cx.observe_window_activation(window, |view, _, cx| view.show_layers(cx)).detach();
        let (frame, theme) = (Rc::new(session.frame(&metrics)), Rc::new(theme));
        let painter = Painter {
            frame: frame.clone(),
            theme: theme.clone(),
            metrics: metrics.clone(),
            geometry: Geometry { width: 0., height: 0., line_height: metrics.line_height, tab_scroll: 0. },
            preedit_popup: None,
        };
        Self {
            text: cx.new(|_| TextLayer::new(painter.clone())),
            cursor: cx.new(|cx| CursorLayer::new(painter, cx)),
            theme,
            shown_by: settings,
            installed_fonts,
            frame,
            session,
            focus,
            metrics,
            size: size(gpui::px(0.), gpui::px(0.)),
            title: String::new(),
            drag: None,
            tab_scroll: 0.,
        }
    }

    pub(crate) fn geometry(&self) -> Geometry {
        let (width, height) = (self.size.width.into(), self.size.height.into());
        Geometry { width, height, line_height: self.metrics.line_height, tab_scroll: self.tab_scroll }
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
        self.follow_settings(window, cx);
        self.show_frame();
        self.show_layers(cx);
        let title = self.title();
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
        cx.notify();
        platform::request_redraw(window);
        result
    }

    /// 今の状態の表示を作る。見ているタブが変わったら、そこまでタブの並びを送る。
    fn show_frame(&mut self) {
        let frame = Rc::new(self.session.frame(&self.metrics));
        let old = std::mem::replace(&mut self.frame, frame);
        if let Some(bar) = &self.frame.tabs {
            let shown = |bar: &TabBar| bar.tabs.iter().find(|t| t.is_shown).map(|t| t.buffer);
            let is_same = |old: &TabBar| shown(old) == shown(bar) && old.rect == bar.rect;
            let reveal = !old.tabs.as_ref().is_some_and(is_same);
            self.tab_scroll = self.geometry().tab_scroll(bar, &self.metrics, reveal);
        }
    }

    /// 今の表示を 2 枚の層に渡す。
    fn show_layers(&mut self, cx: &mut Context<Self>) {
        let painter = Painter {
            frame: self.frame.clone(),
            theme: self.theme.clone(),
            metrics: self.metrics.clone(),
            geometry: self.geometry(),
            preedit_popup: self.session.editor().preedit_popup(),
        };
        self.text.update(cx, |layer, cx| layer.show(&painter, cx));
        self.cursor.update(cx, |layer, cx| layer.show(painter, &self.shown_by, cx));
    }

    /// 変わった設定を見た目に移す。文字の寸法が変われば、画面に入る段の数も数え直させる。
    fn follow_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.session.editor().settings();
        if *settings == self.shown_by {
            return;
        }
        let old = std::mem::replace(&mut self.shown_by, settings.clone());
        let new = &self.shown_by;
        if (&new.theme, &new.colors) != (&old.theme, &old.colors) {
            self.theme = Rc::new(new.theme());
            color_title_bar(&self.theme, window);
        }
        let text = |s: &Settings| (s.font_size, s.tab_width, s.fonts.clone());
        if text(new) != text(&old) {
            self.metrics = Metrics::new(window.text_system().clone(), self.installed_fonts.clone(), new);
            self.resize(cx);
        }
    }

    /// 広さと行の高さを編集器に伝える。
    fn resize(&mut self, cx: &mut Context<Self>) {
        let (width, height) = (self.size.width.into(), self.size.height.into());
        let resize = Input::Resize { width, height, line_height: self.metrics.line_height };
        let _ = self.session.handle(resize, &mut UiHost { metrics: &self.metrics, cx });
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

    fn mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.dragging() {
            self.drag_to(e.position.x.into(), e.position.y.into(), false, window, cx);
        } else {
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

    fn mouse_up(&mut self, e: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.drag_to(e.position.x.into(), e.position.y.into(), true, window, cx);
        self.drag = None;
    }

    fn wheel(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let rows = match e.delta {
            ScrollDelta::Lines(lines) => -lines.y,
            ScrollDelta::Pixels(pixels) => -f32::from(pixels.y) / self.metrics.line_height,
        };
        if rows == 0. {
            return;
        }
        if e.modifiers.control {
            let command = if rows < 0. { "text-scale-increase" } else { "text-scale-decrease" };
            let press = Input::Press { window: None, action: Action::Command(command) };
            let _ = self.input(press, window, cx);
            return;
        }
        let (x, y): (f32, f32) = (e.position.x.into(), e.position.y.into());
        let frame = self.frame.clone();
        if let Some(bar) = frame.tabs.as_ref().filter(|bar| contains(bar.rect, x, y)) {
            self.tab_scroll += rows * self.metrics.line_height;
            self.tab_scroll = self.geometry().tab_scroll(bar, &self.metrics, false);
            self.show_layers(cx);
        } else if let Some(id) = self.pane_at(x, y) {
            let _ = self.input(Input::Scroll { window: id, rows: rows.into() }, window, cx);
        }
    }

    /// ポインタの形が変わる所。後のものほど手前。
    fn pointers(&self) -> Vec<(Rect, CursorStyle)> {
        let geometry = self.geometry();
        let text = self.frame.windows.iter().filter(|w| !w.is_panel).map(|w| {
            let body = geometry.body(w);
            (Rect { width: (body.width - SCROLLBAR_WIDTH).max(0.), ..body }, CursorStyle::IBeam)
        });
        let borders = self.frame.borders.iter().map(|b| {
            let is_row = b.axis == Axis::Row;
            (geometry.grip(b), if is_row { CursorStyle::ResizeLeftRight } else { CursorStyle::ResizeUpDown })
        });
        text.chain(borders).collect()
    }

    fn pane_at(&self, x: f32, y: f32) -> Option<WindowId> {
        self.frame.windows.iter().find(|w| contains(w.rect, x, y)).map(|w| w.id)
    }

    fn dropped(&mut self, files: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let at = window.mouse_position();
        let pane = self.pane_at(at.x.into(), at.y.into());
        let _ = self.input(Input::Drop { window: pane, paths: files.paths().to_vec() }, window, cx);
    }
}

/// 右のボタンで貼り付ける。
const PASTE: &str = "yank";

fn color_title_bar(theme: &Theme, window: &Window) {
    let color = |part| theme.color(part).rgb();
    let (background, text) = (color(Part::TitleBarBackground), color(Part::TitleBarForeground));
    platform::color_title_bar(window, background, text, theme.is_dark());
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.viewport_size() != self.size {
            self.size = window.viewport_size();
            self.resize(cx);
            self.show_frame();
            self.show_layers(cx);
        }
        // 読み上げるソフトが動いていなければ、作らない
        let speech = if window.is_a11y_active() { Speech::of(&self.frame) } else { Speech::default() };
        let pointers = self.pointers();
        let (view, focus) = (cx.entity(), self.focus.clone());
        div()
            .id("editor")
            .role(Role::MultilineTextInput)
            .aria_label(speech.place)
            .aria_value(speech.line)
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_any_mouse_down(cx.listener(Self::mouse_down))
            .on_drop(cx.listener(Self::dropped))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::wheel))
            .child(
                canvas(
                    move |_, window, _| {
                        let mut placed = Vec::with_capacity(pointers.len());
                        for (rect, style) in pointers {
                            placed.push((window.insert_hitbox(bounds(rect), HitboxBehavior::Normal), style));
                        }
                        placed
                    },
                    move |bounds, pointers, window, cx| {
                        for (hitbox, style) in &pointers {
                            window.set_cursor_style(*style, hitbox);
                        }
                        window.handle_input(&focus, gpui::ElementInputHandler::new(bounds, view), cx);
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(self.text.clone().cached(StyleRefinement::default().absolute().size_full()))
            .child(self.cursor.clone())
            .child(Notice(speech.note))
    }
}
