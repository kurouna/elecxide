//! 演出の図形を描く。

use effects::{Point, Shape};
use gpui::{
    App, BoxShadow, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, StrokeOptions, Window, fill,
    linear_color_stop, linear_gradient, point, px, size,
};

use crate::draw::paint::{Painter, hsla};

/// にじみの芯の大きさと、ぼけの強さ。にじむ範囲に対する割合。縁でほとんど見えなくなる。
const MIST_CORE: f32 = 0.5;
const MIST_BLUR: f32 = 0.25;

fn at(p: Point) -> gpui::Point<Pixels> {
    point(px(p.x), px(p.y))
}

/// 1 つの層にまとめるので、類ごとに重なり、描く手間も類の数で済む。
pub(super) fn paint(shapes: &[Shape], painter: &Painter, window: &mut Window, cx: &mut App) {
    window.paint_layer(|window| shapes.iter().for_each(|shape| paint_one(shape, painter, window, cx)));
}

fn around(center: Point, radius: f32) -> gpui::Bounds<Pixels> {
    gpui::Bounds::centered_at(at(center), size(px(radius * 2.), px(radius * 2.)))
}

fn outline(mut path: PathBuilder, points: &[Point], closed: bool) -> Option<gpui::Path> {
    path.add_polygon(&points.iter().copied().map(at).collect::<Vec<_>>(), closed);
    path.build().ok()
}

fn paint_one(shape: &Shape, painter: &Painter, window: &mut Window, cx: &mut App) {
    match shape {
        Shape::Mist { at: center, radius, color } => {
            let core = radius * MIST_CORE;
            let blur = BoxShadow::new(px(0.), px(0.), hsla(*color)).blur_radius(px(radius * MIST_BLUR));
            window.paint_drop_shadows(around(*center, core), px(core).into(), &[blur]);
        }
        Shape::Light { at: center, radius, color } => {
            window.paint_quad(fill(around(*center, *radius), hsla(*color)).corner_radii(px(*radius)));
        }
        Shape::Stroke { points, width, color } => {
            let options = StrokeOptions {
                line_width: *width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            let path = PathBuilder::default().with_style(PathStyle::Stroke(options));
            if let Some(path) = outline(path, points, false) {
                window.paint_path(path, hsla(*color));
            }
        }
        Shape::Fill { points, color } => {
            if let Some(path) = outline(PathBuilder::fill(), points, true) {
                window.paint_path(path, hsla(*color));
            }
        }
        Shape::Shade { points, angle, from, to } => {
            if let Some(path) = outline(PathBuilder::fill(), points, true) {
                // gpui は、真上を 0 度とする
                let stop = |color, at| linear_color_stop(hsla(color), at);
                let shade = linear_gradient(angle.to_degrees() + 90., stop(*from, 0.), stop(*to, 1.));
                window.paint_path(path, shade);
            }
        }
        Shape::Text { at, size, text } => painter.emoji(text, at.x, at.y, *size, window, cx),
    }
}
