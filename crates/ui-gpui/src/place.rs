//! ウィンドウの場所を、画面の並びに合わせて読み書きする。どこに置くかは `host::placement` が決める。

use editor::Rect;
use gpui::{App, Bounds, DisplayId, Pixels, PlatformDisplay, Window, WindowBounds};
use host::placement::{Placement, Screen};

use crate::draw::paint::bounds;

fn name(display: &dyn PlatformDisplay) -> Option<String> {
    display.uuid().ok().map(|uuid| uuid.to_string())
}

fn rect(b: Bounds<Pixels>) -> Rect {
    let [x, y, width, height] = [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from);
    Rect { x, y, width, height }
}

/// 開く画面と場所。画面が分からなければ、OS に任せる。
pub(crate) fn restored(saved: Option<&Placement>, cx: &App) -> (Option<DisplayId>, Option<WindowBounds>) {
    let primary = cx.primary_display().map(|display| display.id());
    let mut displays = cx.displays();
    displays.sort_by_key(|display| Some(display.id()) != primary);
    let screen =
        |d: &std::rc::Rc<dyn PlatformDisplay>| Screen { name: name(&**d), area: rect(d.visible_bounds()) };
    let screens: Vec<_> = displays.iter().map(screen).collect();
    let Some((at, area)) = Placement::on(saved, &screens) else { return (None, None) };
    let area = bounds(area);
    let is_maximized = saved.is_some_and(|saved| saved.is_maximized);
    let state = if is_maximized { WindowBounds::Maximized(area) } else { WindowBounds::Windowed(area) };
    (displays.get(at).map(|display| display.id()), Some(state))
}

pub(crate) fn current(place: WindowBounds, window: &Window, cx: &App) -> Placement {
    Placement {
        screen: window.display(cx).and_then(|display| name(&*display)),
        area: rect(place.get_bounds()),
        is_maximized: matches!(place, WindowBounds::Maximized(_)),
    }
}
