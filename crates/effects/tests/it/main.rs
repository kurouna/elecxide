mod caret;
mod effect;
mod elenyan;
mod slime;
mod star_cat;

use std::time::Duration;

use constants::effects::TICK;
use effects::{Area, Choice, Next, Point, Scene, Seen, Shape, Stage};
use style::Color;

const DARK: Color = Color(0x1020_30ff);
const HOME: Point = Point::new(100., 100.);

fn scene() -> Scene {
    let pane = Area { x: 0., y: 0., width: 800., height: 600. };
    Scene { pane, line_height: 20., background: DARK }
}

fn seen(caret: Point) -> Seen<u32> {
    Seen { key: 1, scene: scene(), caret: Some(caret), shift: Point::default() }
}

/// `HOME` にカーソルを置いて始める。猫は子猫。
fn stage(name: &str) -> Stage<u32> {
    stage_with(name, 1)
}

fn stage_with(name: &str, cat: usize) -> Stage<u32> {
    let mut stage = Stage::default();
    stage.choose(Choice { name, cat, is_smooth: false });
    stage.show(Some(seen(HOME)), Duration::ZERO);
    stage
}

fn ticks(n: u32) -> Duration {
    TICK * n
}

/// 1 コマずつ進める。返すのは、終わりの時刻。
fn run(stage: &mut Stage<u32>, from: Duration, count: u32) -> Duration {
    (1..=count).for_each(|n| stage.advance(from + ticks(n)));
    from + ticks(count)
}

/// 図形の点をすべて挙げる。
fn points(shapes: &[Shape]) -> Vec<Point> {
    let points = shapes.iter().flat_map(|shape| match shape {
        Shape::Mist { at, .. } | Shape::Light { at, .. } | Shape::Text { at, .. } => vec![*at],
        Shape::Stroke { points, .. } | Shape::Fill { points, .. } | Shape::Shade { points, .. } => {
            points.clone()
        }
    });
    points.collect()
}

fn center(shapes: &[Shape]) -> Point {
    let all = points(shapes);
    let sum = all.iter().fold(Point::default(), |a, b| a + *b);
    Point::new(sum.x / all.len() as f32, sum.y / all.len() as f32)
}

/// 点滅のほかに、することが無い。
fn is_resting(next: Next) -> bool {
    next != Next::Frame
}
