use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use constants::ui::{
    BOTTOM_HEIGHT, BOTTOM_MARGIN, LIST_LINE_HEIGHT, LIST_MARGIN, MODE_LINE_HEIGHT, SPARE_PIXELS,
    TAB_BAR_HEIGHT, TEXT_EDGE, TEXT_MARGIN, TRAY_NOTICE, TRAY_QUIT, TRAY_SHOW, UNSAVED, WINDOW_TITLE,
};
use editor::{Frame, Handled, HostEvent, Input, Rect, Sizes, TabBar};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::StreamExt as _;
use gpui::{
    Context, DispatchPhase, Entity, FocusHandle, HitboxBehavior, IntoElement, KeyDownEvent, MouseButton,
    MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, RenderImage, Role, Size, StyleRefinement,
    Window, WindowBounds, canvas, div, prelude::*, size,
};
use host::{Request, Session};
use platform::{Tray, TrayEvent, TrayText};
use settings::Settings;
use style::{Part, Theme};

use crate::dialog;
use crate::draw::layers::{CursorLayer, TextLayer};
use crate::draw::measure::{Metrics, UiHost};
use crate::draw::paint::{Painter, bounds};
use crate::draw::pictures;
use crate::input::keys;
use crate::input::mouse::{Drag, OUTSIDE};
use crate::input::wheel::Notches;
use crate::layout::attention::attention;
use crate::layout::geometry::Geometry;
use crate::layout::rasters::{Rasters, Wanted};
use crate::place;
use crate::speech::{Notice, Speech};

/// 描く所。広さが同じでも、画面の倍率が変われば、絵の画素の数が変わる。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Surface {
    size: Size<Pixels>,
    /// 論理 px に対する、画面の画素の数。
    scale: f32,
}

impl Surface {
    fn of(window: &Window) -> Self {
        Self { size: window.viewport_size(), scale: window.scale_factor() }
    }
}

pub(crate) struct EditorView {
    pub(crate) session: Session,
    pub(crate) focus: FocusHandle,
    pub(crate) metrics: Metrics,
    theme: Rc<Theme>,
    surface: Surface,
    /// 今の見た目を作った設定。
    shown_by: Settings,
    installed_fonts: Rc<[String]>,
    /// いつも今の状態のもの。状態を変えたら `update` が作り直す。
    pub(crate) frame: Rc<Frame>,
    /// カーソルのそばに出しているものの場所。
    pub(crate) popup: Option<Rect>,
    text: Entity<TextLayer>,
    pub(crate) cursor: Entity<CursorLayer>,
    title: String,
    pub(crate) drag: Option<Drag>,
    /// タブの並びを左へずらす幅。
    pub(crate) tab_scroll: f32,
    /// 文字の大きさを変えるために回した、ホイールの量。
    pub(crate) notches: Notches,
    /// ポインタのある所。
    pub(crate) pointer: (f32, f32),
    /// ポインタを、押せる所の形で描いた。
    pub(crate) is_hand: bool,
    pictures: Rasters<Arc<RenderImage>>,
    /// 最小化していないときの、ウィンドウの場所。
    place: WindowBounds,
    /// 閉じても動き続ける間の、通知領域のアイコン。
    tray: Option<Tray>,
    /// 設定のフォルダ。
    config: PathBuf,
    /// 保存していないものがあるので、シャットダウンを断っている。
    holds_shutdown: bool,
    tray_events: UnboundedSender<TrayEvent>,
}

const SIZES: Sizes = Sizes {
    tabs: TAB_BAR_HEIGHT,
    mode_line: MODE_LINE_HEIGHT,
    bottom: BOTTOM_HEIGHT,
    bottom_margin: BOTTOM_MARGIN,
    text_margin: TEXT_MARGIN,
    text_edge: TEXT_EDGE,
    list_line: LIST_LINE_HEIGHT,
    list_margin: LIST_MARGIN,
};

impl EditorView {
    pub fn new(
        mut session: Session,
        config: PathBuf,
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
                let polled = this.update_in(cx, Self::poll);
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
        cx.observe_window_activation(window, |view, window, cx| {
            let is_active = window.is_window_active();
            if !is_active {
                view.keep_place(window, cx);
            }
            let event = HostEvent::Activated(is_active);
            let _ = view.session.handle(Input::Host(event), &mut UiHost { metrics: &view.metrics, cx });
            view.changed(window, cx);
        })
        .detach();
        cx.observe_window_bounds(window, |view, window, _| view.note_place(window)).detach();
        let (switched, mut switches) = unbounded();
        let _ = switched.unbounded_send(());
        platform::on_ime_change(window, move || _ = switched.unbounded_send(()));
        cx.spawn_in(window, async move |this, cx| {
            while switches.next().await.is_some() {
                if this.update_in(cx, Self::input_method_switched).is_err() {
                    return;
                }
            }
        })
        .detach();
        let (tray_events, mut asked) = unbounded();
        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = asked.next().await {
                if this.update_in(cx, |view, window, cx| view.tray_asked(event, window, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        let (frame, theme) = (Rc::new(session.frame(&metrics)), Rc::new(theme));
        let painter = Painter {
            frame: frame.clone(),
            theme: theme.clone(),
            metrics: metrics.clone(),
            geometry: Geometry { width: 0., height: 0., tab_scroll: 0. },
            popup: None,
            pointed_code: None,
            pictures: Rc::default(),
        };
        let mut view = Self {
            text: cx.new(|_| TextLayer::new(painter.clone())),
            cursor: cx.new(|cx| CursorLayer::new(painter, cx)),
            theme,
            shown_by: settings,
            installed_fonts,
            frame,
            session,
            focus,
            metrics,
            surface: Surface { size: size(gpui::px(0.), gpui::px(0.)), scale: window.scale_factor() },
            title: String::new(),
            drag: None,
            tab_scroll: 0.,
            popup: None,
            notches: Notches::default(),
            pointer: OUTSIDE,
            is_hand: false,
            pictures: Rasters::new(SPARE_PIXELS),
            place: window.window_bounds(),
            tray: None,
            config,
            holds_shutdown: false,
            tray_events,
        };
        view.follow_tray(window);
        view
    }

    /// 閉じても動き続ける設定の間だけ、アイコンを出しておく。
    fn follow_tray(&mut self, window: &Window) {
        if !self.shown_by.close_to_tray {
            self.tray = None;
        } else if self.tray.is_none() {
            let text = TrayText { name: WINDOW_TITLE, show: TRAY_SHOW, quit: TRAY_QUIT };
            let events = self.tray_events.clone();
            self.tray = Tray::new(window, text, &self.config, move |event| _ = events.unbounded_send(event));
        }
    }

    /// アイコンから頼まれた。ウィンドウは、もう出ている。
    fn tray_asked(&mut self, event: TrayEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            TrayEvent::Show => self.changed(window, cx),
            TrayEvent::Quit => _ = self.input(Input::Host(HostEvent::QuitRequested), window, cx),
        }
    }

    fn hide(&mut self, window: &Window, cx: &Context<Self>) {
        self.keep_place(window, cx);
        // アイコンが無いのに隠すと、もう出す方法が無い
        let Some(tray) = self.tray.as_ref().filter(|tray| tray.is_shown()) else {
            return window.minimize_window();
        };
        tray.hide_window();
        if self.session.should_tell_hidden() {
            tray.tell(WINDOW_TITLE, TRAY_NOTICE);
        }
    }

    /// 保存していないものがある間は、サインアウトやシャットダウンで黙って終わらされないようにする。
    fn guard_unsaved(&mut self, window: &Window) {
        let has_unsaved = self.session.editor().has_unsaved();
        if has_unsaved != self.holds_shutdown {
            self.holds_shutdown = has_unsaved;
            platform::hold_shutdown(window, has_unsaved.then_some(UNSAVED));
        }
    }

    /// 最小化している間は読まない。最大化していたことが分からなくなる。
    fn note_place(&mut self, window: &Window) {
        if !platform::is_minimized(window) {
            self.place = window.window_bounds();
        }
    }

    /// ウィンドウの場所を覚える。動かすたびではなく、離れるときと終えるときに。
    fn keep_place(&mut self, window: &Window, cx: &Context<Self>) {
        self.note_place(window);
        self.session.remember_placement(place::current(self.place, window, cx));
    }

    pub(crate) fn geometry(&self) -> Geometry {
        let (width, height) = (self.surface.size.width.into(), self.surface.size.height.into());
        Geometry { width, height, tab_scroll: self.tab_scroll }
    }

    /// 裏の仕事の返事を取り込む。
    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.poll(&mut UiHost { metrics: &self.metrics, cx }) {
            self.changed(window, cx);
        }
    }

    fn input_method_switched(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = platform::ime_writes_japanese(window);
        self.session.os_input_method_changed(state, &mut UiHost { metrics: &self.metrics, cx });
        self.changed(window, cx);
    }

    /// 状態が変わった。今の表示を作り、すぐに描かせる。
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for request in self.session.take_requests() {
            match request {
                Request::ToggleOsInputMethod => {
                    if !platform::toggle_ime(window) {
                        self.session.os_input_method_stays(&mut UiHost { metrics: &self.metrics, cx });
                    }
                }
                Request::DropOsComposition => platform::drop_composition(window),
                Request::Browse(address) => cx.open_url(&address),
                Request::Choose(request, dialog) => dialog::show(request, dialog, window, cx),
                Request::Hide => self.hide(window, cx),
                Request::Notify(told) => {
                    let how = attention(
                        window.is_window_active(),
                        self.tray.as_ref().is_some_and(|tray| tray.is_shown()),
                    );
                    if how.flashes {
                        platform::attract(window);
                    }
                    self.tray.iter().filter(|_| how.tells).for_each(|tray| tray.tell(WINDOW_TITLE, &told));
                }
                Request::Quit => {
                    self.keep_place(window, cx);
                    // 待ち切れなくても、使う人をこれ以上は待たせない
                    let _ = self.session.shut_down();
                    cx.quit();
                }
            }
        }
        self.guard_unsaved(window);
        self.follow_settings(window, cx);
        self.show_frame();
        self.show_layers(window, cx);
        let title = self.title();
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
        cx.notify();
        platform::request_redraw(window);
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
    pub(crate) fn show_layers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = pictures::wanted(&self.frame, self.surface.scale);
        self.make_pictures(&wanted, window, cx);
        let mut painter = Painter {
            frame: self.frame.clone(),
            theme: self.theme.clone(),
            metrics: self.metrics.clone(),
            geometry: self.geometry(),
            popup: self.session.editor().popup().map(Rc::new),
            pointed_code: None,
            pictures: wanted.iter().map(|want| self.pictures.find(want).cloned()).collect(),
        };
        self.popup = painter.floating_rect();
        painter.pointed_code = self.pointed_code();
        self.text.update(cx, |layer, cx| layer.show(&painter, cx));
        self.cursor.update(cx, |layer, cx| layer.show(painter, &self.shown_by, cx));
        self.show_pointed(cx);
        self.pictures.sweep(&wanted).into_iter().for_each(|image| _ = window.drop_image(image));
    }

    /// まだ画素にしていない絵を裏で作り、できたら描き直す。
    fn make_pictures(&mut self, wanted: &[Wanted], window: &mut Window, cx: &mut Context<Self>) {
        for want in self.pictures.show(wanted) {
            let (renderer, making) = (cx.svg_renderer(), want.clone());
            let made = cx.background_spawn(async move { pictures::make(&making, renderer) });
            cx.spawn_in(window, async move |this, cx| {
                let image = made.await;
                let _ = this.update_in(cx, |view, window, cx| {
                    view.pictures.made(want, image);
                    view.show_layers(window, cx);
                    cx.notify();
                });
            })
            .detach();
        }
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
        if new.close_to_tray != old.close_to_tray {
            self.follow_tray(window);
        }
        let new = &self.shown_by;
        let text = |s: &Settings| (s.font_size, s.tab_width, s.fonts.clone());
        if text(new) != text(&old) {
            self.metrics = Metrics::new(window.text_system().clone(), self.installed_fonts.clone(), new);
            self.resize(cx);
        }
    }

    /// 広さと行の高さを編集器に伝える。
    fn resize(&mut self, cx: &mut Context<Self>) {
        let (width, height) = (self.surface.size.width.into(), self.surface.size.height.into());
        let resize = Input::Resize { width, height, line_height: self.metrics.line_height, sizes: SIZES };
        let _ = self.session.handle(resize, &mut UiHost { metrics: &self.metrics, cx });
    }

    pub(crate) fn input(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) -> Handled {
        let handled = self.session.handle(input, &mut UiHost { metrics: &self.metrics, cx });
        self.answered(handled, window, cx)
    }

    fn answered(&mut self, handled: Handled, window: &mut Window, cx: &mut Context<Self>) -> Handled {
        // 使わなかったキーの後には文字が続く。描き直しは、その 1 度で済ませる
        if handled == Handled::Yes {
            self.cursor.update(cx, CursorLayer::touch);
            self.changed(window, cx);
        }
        handled
    }

    fn title(&self) -> String {
        format!("{} - {WINDOW_TITLE}", self.session.editor().title())
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let chord = keys::chord(&e.keystroke, &platform::KEYS, cx.keyboard_layout().name());
        let Some(chord) = chord.filter(|_| !e.prefer_character_input) else { return };
        let typed = keys::text_of(&e.keystroke, chord, true);
        let handled = self.session.key(chord, typed, &mut UiHost { metrics: &self.metrics, cx });
        if self.answered(handled, window, cx) == Handled::No {
            // OS に文字の入力を任せる。ただし IME を外している間は、文字が届かない
            if self.session.accepts_os_input_method() {
                return;
            }
            let is_text = self.session.editor().takes_text();
            if let Some(c) = keys::text_of(&e.keystroke, chord, is_text) {
                self.typed(c.encode_utf8(&mut [0; 4]), window, cx);
            }
        }
        cx.stop_propagation();
    }
}

fn color_title_bar(theme: &Theme, window: &Window) {
    let color = |part| theme.color(part).rgb();
    let (background, text) = (color(Part::TitleBarBackground), color(Part::TitleBarForeground));
    platform::color_title_bar(window, background, text, theme.is_dark());
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let surface = Surface::of(window);
        if surface != self.surface {
            self.surface = surface;
            self.resize(cx);
            self.show_frame();
            self.show_layers(window, cx);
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
                        // `on_mouse_move` と `on_mouse_up` は、ウィンドウの外へ引いたときに呼ばれない
                        let (moving, released, leaving) = (view.clone(), view.clone(), view.clone());
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble {
                                moving.update(cx, |view, cx| view.mouse_move(e, window, cx));
                            }
                        });
                        window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble {
                                leaving.update(cx, |view, cx| view.mouse_exit(window, cx));
                            }
                        });
                        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
                                released.update(cx, |view, cx| view.mouse_up(e, window, cx));
                            }
                        });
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
