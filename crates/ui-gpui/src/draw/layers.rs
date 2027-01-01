//! 重ねて描く 2 枚。下の本文は、内容が変わるまで前の絵を使い回す。上のカーソルと演出だけが動く。

use std::rc::Rc;
use std::time::Instant;

use editor::{CursorShape, Frame, Rect};
use effects::{Area, Choice, Next, Stage};
use gpui::{App, Canvas, ContentMask, Context, IntoElement, Render, Styled, Task, Window, canvas};
use settings::Settings;
use style::Part;

use crate::draw::paint::{Painter, bounds};
use crate::draw::{crt, shapes};
use crate::layout::follow::{Place, Shown, center, seen};
use crate::layout::geometry::{CaretPlace, Geometry};
use crate::layout::list::Pointed;

fn layer(paint: impl FnOnce(&mut Window, &mut App) + 'static) -> Canvas<()> {
    canvas(|_, _, _| (), move |_, (), window, cx| paint(window, cx)).absolute().size_full()
}

pub(crate) struct TextLayer {
    painter: Painter,
}

impl TextLayer {
    pub fn new(painter: Painter) -> Self {
        Self { painter }
    }

    pub fn show(&mut self, painter: &Painter, cx: &mut Context<Self>) {
        if !self.painter.looks_like(painter) {
            self.painter = painter.clone();
            cx.notify();
        }
    }
}

impl Render for TextLayer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let painter = self.painter.clone();
        layer(move |window, cx| painter.paint(window, cx))
    }
}

pub(crate) struct CursorLayer {
    painter: Painter,
    stage: Stage<Place>,
    /// 前に見せたもの。
    shown: Option<(Rc<Frame>, Geometry)>,
    /// 今の表示のカーソル。演出の 1 コマごとに測り直さない。
    caret: Option<CaretPlace>,
    pointed: Option<Pointed>,
    /// `pointed` をつかんで引いている。
    is_held: bool,
    shows_crt: bool,
    /// 時刻の 0。
    start: Instant,
    /// 次に描き直す約束。
    wake: Option<Task<()>>,
}

impl CursorLayer {
    pub fn new(painter: Painter, cx: &mut Context<Self>) -> Self {
        let start = cx.background_executor().now();
        Self {
            painter,
            stage: Stage::default(),
            shown: None,
            caret: None,
            pointed: None,
            is_held: false,
            shows_crt: false,
            start,
            wake: None,
        }
    }

    /// 使う人が何かした。裏の返事では呼ばないので、返事が続いても点滅は乱れない。
    pub fn touch(&mut self, cx: &mut Context<Self>) {
        self.stage.touch(cx.background_executor().now() - self.start);
    }

    /// 状態が変わるたびに呼ぶ。
    pub fn show(&mut self, painter: Painter, settings: &Settings, cx: &mut Context<Self>) {
        let now = cx.background_executor().now() - self.start;
        let old = self.shown.as_ref().map(|(frame, geometry)| Shown { frame, geometry: *geometry });
        let new = Shown { frame: &painter.frame, geometry: painter.geometry };
        self.caret = painter.geometry.caret(&painter.frame, &painter.metrics);
        let seen = seen(old, new, self.caret.as_ref(), painter.theme.color(Part::Background));
        self.stage.choose(Choice {
            name: &settings.cursor_vfx,
            cat: settings.elenyan_variant,
            is_smooth: settings.smooth_cursor,
        });
        self.stage.show(seen, now);
        self.shown = Some((painter.frame.clone(), painter.geometry));
        self.shows_crt = settings.shows_crt(&painter.theme);
        self.painter = painter;
        cx.notify();
    }

    /// ポインタの下のものが変わったときだけ、この層を描き直す。
    pub fn point(&mut self, pointed: Option<Pointed>, is_held: bool, cx: &mut Context<Self>) {
        if (self.pointed, self.is_held) != (pointed, is_held) {
            (self.pointed, self.is_held) = (pointed, is_held);
            cx.notify();
        }
    }

    /// 次に描き直す時を決める。
    fn schedule(&mut self, next: Next, window: &mut Window, cx: &mut Context<Self>) {
        self.wake = match next {
            Next::Stop => None,
            Next::Frame => {
                window.request_animation_frame();
                None
            }
            Next::After(wait) => Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })),
        };
    }

    fn all(&self) -> Rect {
        let Geometry { width, height, .. } = self.painter.geometry;
        Rect { x: 0., y: 0., width, height }
    }
}

impl Render for CursorLayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now() - self.start;
        self.stage.advance(now);
        // ほかのウィンドウに移ったら、薄くして、出ているものが消えたら止める
        let is_active = window.is_window_active();
        let next = if is_active {
            self.stage.next(now)
        } else {
            self.stage.rest();
            self.stage.next_unwatched()
        };
        self.schedule(next, window, cx);

        let place = self.caret;
        let pane = |Area { x, y, width, height }| Rect { x, y, width, height };
        let clip = self.stage.pane().map(pane);
        let caret = self.stage.caret(now).zip(place).filter(|(c, _)| c.is_on || !is_active);
        let caret = caret.map(|(caret, place)| {
            let by = caret.at - center(&place);
            let rect = Rect { x: place.rect.x + by.x, y: place.rect.y + by.y, ..place.rect };
            (rect, place)
        });
        let (shapes, painter) = (self.stage.shapes(), self.painter.clone());
        // ポインタが出て行ったことは、動いた知らせでは分からない。つかんでいれば、窓の外へ引いても離れない
        let pointed = self.pointed.filter(|_| self.is_held || window.is_window_hovered());
        let crt = self.shows_crt.then(|| self.all());
        layer(move |window, cx| {
            pointed.into_iter().for_each(|pointed| painter.pointed(pointed, window));
            if let Some((rect, place)) = caret {
                window.with_content_mask(Some(ContentMask { bounds: bounds(place.clip) }), |window| {
                    painter.cursor(place.shape, rect, is_active, window);
                    if is_active && place.shape == CursorShape::Block {
                        painter.under_cursor(rect, window, cx);
                    }
                });
            }
            if let Some(clip) = clip {
                window.with_content_mask(Some(ContentMask { bounds: bounds(clip) }), |window| {
                    shapes::paint(&shapes, &painter, window, cx);
                });
            }
            painter.popups(window, cx);
            if let Some(all) = crt {
                crt::paint(all, window);
            }
        })
    }
}
