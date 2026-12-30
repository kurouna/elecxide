//! エレニャンの絵。幅 64、高さ 40 の升目に、右向きで描く。元: elecxzy `ElenyanSprite1`

use std::sync::LazyLock;

use style::Color;

use crate::shape::{Point, ellipse};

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
/// 尻尾の付け根、足の付け根の高さ、目の真ん中。
pub(crate) const TAIL_ROOT: Point = Point::new(14., 27.);
pub(crate) const HIP: f32 = 27.;
pub(crate) const EYES: Point = Point::new(46., 16.);

const FUR: Color = Color(0xffd1_a9ff);
const STRIPE: Color = Color(0xe28c_47ff);
const LINE: Color = Color(0x5c38_26ff);
const EYE: Color = Color(0x4a2f_22ff);
const PINK: Color = Color(0xffb2_c1ff);
const CHEEK: Color = Color(0xffb2_c199);
const WHITE: Color = Color(0xffff_ffff);
/// 輪郭の太さ。
const OUTLINE: f32 = 1.6;

const fn p(x: f32, y: f32) -> Point {
    Point::new(x, y)
}

/// 制御点 2 つの曲線。
fn curve(from: Point, a: Point, b: Point, to: Point) -> Vec<Point> {
    const STEPS: usize = 10;
    let at = |n: usize| {
        let t = n as f32 / STEPS as f32;
        let s = 1. - t;
        from * (s * s * s) + a * (3. * s * s * t) + b * (3. * s * t * t) + to * (t * t * t)
    };
    (0..=STEPS).map(at).collect()
}

/// 制御点 1 つの曲線。
fn bend(from: Point, a: Point, to: Point) -> Vec<Point> {
    curve(from, from + (a - from) * (2. / 3.), to + (a - to) * (2. / 3.), to)
}

/// 奥から順に並べる。
pub(crate) static PIECES: LazyLock<Vec<Piece>> = LazyLock::new(|| {
    let mut all = Vec::new();
    let mut add = |part, points: Vec<Point>, width, color| all.push(Piece { part, points, width, color });
    // 輪郭の色で太く引いた上に、毛の色で細く引く
    let tail = [
        curve(TAIL_ROOT, p(14., 19.), p(13., 9.), p(13., 5.)),
        curve(p(13., 5.), p(13., 3.), p(11., 4.), p(12., 7.)),
    ]
    .concat();
    let leg = |x: f32, foot: f32| vec![p(x, HIP), p(foot, 38.)];
    let limbs = [(Part::Leg(false), leg(17., 17.)), (Part::Tail, tail), (Part::Leg(true), leg(30., 30.))];
    for (part, points) in limbs {
        add(part, points.clone(), Some(6.), LINE);
        add(part, points, Some(3.), FUR);
    }
    let mut outlined = |part, points: Vec<Point>| {
        let mut edge = points.clone();
        edge.push(points[0]);
        add(part, points, None, FUR);
        add(part, edge, Some(OUTLINE), LINE);
    };
    outlined(Part::Body, ellipse(p(28., 24.), 14., 10.5));
    outlined(Part::Body, ellipse(p(46., 18.), 12., 10.5));
    outlined(Part::Body, vec![p(36., 11.), p(37., 2.), p(43., 8.)]);
    outlined(Part::Body, vec![p(47., 8.), p(53., 2.), p(54., 11.)]);
    for ear in [[p(38., 9.5), p(38.5, 4.5), p(41.5, 8.)], [p(48.5, 8.), p(51.5, 4.5), p(52.2, 9.5)]] {
        add(Part::Body, ear.to_vec(), None, PINK);
    }
    for (from, a, to, width) in [
        (p(26., 15.), p(24., 20.), p(25., 24.), 2.),
        (p(30., 15.), p(29., 20.), p(30., 23.), 2.),
        (p(43., 9.), p(45., 12.), p(47., 9.), 1.5),
        (p(37., 17.), p(39., 18.), p(39., 19.), 1.5),
        (p(55., 17.), p(53., 18.), p(53., 19.), 1.5),
    ] {
        add(Part::Body, bend(from, a, to), Some(width), STRIPE);
    }
    for x in [38., 53.] {
        add(Part::Body, ellipse(p(x, 20.), 2., 1.2), None, CHEEK);
    }
    for x in [41.5, 50.5] {
        add(Part::Eyes, ellipse(p(x, 16.), 2.2, 2.2), None, EYE);
        add(Part::Eyes, ellipse(p(x + 0.8, 15.2), 0.7, 0.7), None, WHITE);
    }
    add(Part::Body, vec![p(45.5, 17.5), p(46.5, 17.5), p(46., 18.1)], None, PINK);
    let mouth =
        [bend(p(44., 19.2), p(45., 20.2), p(46., 18.8)), bend(p(46., 18.8), p(47., 20.2), p(48., 19.2))];
    add(Part::Body, mouth.concat(), Some(1.3), LINE);
    for (from, to) in [
        (p(36., 17.), p(31., 16.5)),
        (p(35., 19.5), p(30., 20.)),
        (p(56., 17.), p(61., 16.5)),
        (p(55., 19.5), p(60., 20.)),
    ] {
        add(Part::Body, vec![from, to], Some(1.1), LINE.faded(0.7));
    }
    for (part, points) in [(Part::Leg(true), leg(22., 21.)), (Part::Leg(false), leg(34., 34.))] {
        add(part, points.clone(), Some(6.), LINE);
        add(part, points, Some(3.), FUR);
    }
    all
});
