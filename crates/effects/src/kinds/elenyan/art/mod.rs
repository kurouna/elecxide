//! エレニャンの絵。幅 64、高さ 40 の升目に、右向きで描く。1 匹につき 1 ファイル。元: elecxzy `ElenyanSprite.tsx`

mod black;
mod kitten;
mod white;

use std::sync::LazyLock;

use style::Color;

use crate::shape::{Point, curve};

/// 一緒に動くまとまり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Tail,
    /// 奥と手前の足。`true` の組と `false` の組が交互に出る。
    Leg(bool),
    Body,
    Eyes,
}

#[derive(Debug)]
pub(crate) struct Piece {
    pub part: Part,
    pub points: Vec<Point>,
    /// 線の太さ。塗るなら `None`。
    pub width: Option<f32>,
    pub color: Color,
}

pub(crate) const SIZE: Point = Point::new(64., 40.);

#[derive(Debug)]
pub(crate) struct Art {
    /// 奥から順に並べる。
    pub pieces: Vec<Piece>,
    pub tail_root: Point,
    /// 足の付け根と、目の真ん中の高さ。
    pub hip: f32,
    pub eyes: f32,
}

static KITTEN: LazyLock<Art> = LazyLock::new(kitten::draw);
static BLACK: LazyLock<Art> = LazyLock::new(black::draw);
static WHITE: LazyLock<Art> = LazyLock::new(white::draw);

/// 子猫、黒猫、白猫。
pub(crate) fn of(cat: usize) -> &'static Art {
    match cat {
        2 => &BLACK,
        3 => &WHITE,
        _ => &KITTEN,
    }
}

const fn p(x: f32, y: f32) -> Point {
    Point::new(x, y)
}

/// 制御点 1 つの曲線。
fn bend(from: Point, a: Point, to: Point) -> Vec<Point> {
    curve(from, from + (a - from) * (2. / 3.), to + (a - to) * (2. / 3.), to, 10)
}

/// 絵を奥から重ねていく。
#[derive(Default)]
struct Sheet(Vec<Piece>);

impl Sheet {
    fn fill(&mut self, part: Part, points: impl Into<Vec<Point>>, color: Color) {
        self.0.push(Piece { part, points: points.into(), width: None, color });
    }

    fn line(&mut self, part: Part, points: impl Into<Vec<Point>>, width: f32, color: Color) {
        self.0.push(Piece { part, points: points.into(), width: Some(width), color });
    }

    /// 縁取りのある面。
    fn outlined(&mut self, part: Part, points: impl Into<Vec<Point>>, fur: Color, edge: (f32, Color)) {
        let points = points.into();
        let mut closed = points.clone();
        closed.push(points[0]);
        self.fill(part, points, fur);
        self.line(part, closed, edge.0, edge.1);
    }

    /// 縁取りのある太い線。足と尻尾に使う。
    fn limb(&mut self, part: Part, points: impl Into<Vec<Point>>, fur: (f32, Color), edge: (f32, Color)) {
        let points = points.into();
        self.line(part, points.clone(), edge.0, edge.1);
        self.line(part, points, fur.0, fur.1);
    }
}
