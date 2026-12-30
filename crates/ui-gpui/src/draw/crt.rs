//! ブラウン管の見た目。いちばん手前に、走査線と周辺の暗がりを重ねる。

use constants::effects::{CRT_EDGE, CRT_EDGE_WIDTH, CRT_SCANLINE};
use editor::Rect;
use gpui::{Hsla, Window, black, fill, linear_color_stop, linear_gradient};

use crate::draw::paint::bounds;

/// 走査線の周期。線の太さの何倍か。
const PERIOD: usize = 3;

/// 走査線の、上端と太さ。物理ピクセルにそろえ、どの拡大率でも縞の濃さがむらにならないようにする。
pub fn scanlines(height: f32, scale: f32) -> impl Iterator<Item = (f32, f32)> {
    let thickness = scale.round().max(1.);
    let count = (height * scale / (thickness * PERIOD as f32)).ceil() as usize;
    (0..count).map(move |n| ((n * PERIOD) as f32 * thickness / scale, thickness / scale))
}

pub(crate) fn paint(all: Rect, window: &mut Window) {
    let shade = |by: f32| -> Hsla { black().opacity(by) };
    for (y, height) in scanlines(all.height, window.scale_factor()) {
        window.paint_quad(fill(bounds(Rect { y, height, ..all }), shade(CRT_SCANLINE)));
    }
    let (across, down) = (all.width * CRT_EDGE_WIDTH, all.height * CRT_EDGE_WIDTH);
    let edges = [
        (180., Rect { height: down, ..all }),
        (0., Rect { y: all.height - down, height: down, ..all }),
        (90., Rect { width: across, ..all }),
        (270., Rect { x: all.width - across, width: across, ..all }),
    ];
    for (angle, edge) in edges {
        let (dark, clear) = (linear_color_stop(shade(CRT_EDGE), 0.), linear_color_stop(shade(0.), 1.));
        window.paint_quad(fill(bounds(edge), linear_gradient(angle, dark, clear)));
    }
}
