//! 描くもの。

use std::ops::{Add, Mul, Sub};

use style::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// `angle` (ラジアン) の向きへ `length`。
    pub(crate) fn toward(angle: f32, length: f32) -> Self {
        Self::new(angle.cos() * length, angle.sin() * length)
    }

    pub fn length(self) -> f32 {
        self.x.hypot(self.y)
    }

    /// 向き (ラジアン)。右が 0 で、時計回り。
    pub(crate) fn angle(self) -> f32 {
        self.y.atan2(self.x)
    }

    pub(crate) fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    pub(crate) fn turned(self, angle: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self::new(self.x * cos - self.y * sin, self.x * sin + self.y * cos)
    }
}

impl Add for Point {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f32> for Point {
    type Output = Self;

    fn mul(self, by: f32) -> Self {
        Self::new(self.x * by, self.y * by)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    /// `by` だけ広げた範囲に入っているか。
    pub(crate) fn contains(&self, p: Point, by: f32) -> bool {
        p.x >= self.x - by
            && p.x <= self.x + self.width + by
            && p.y >= self.y - by
            && p.y <= self.y + self.height + by
    }
}

/// 描くもの。にじみ、点、面と線、絵文字の順に重なり、同じ類の中では後のものが上になる。
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// 芯の無い、にじんだ光。
    Mist {
        at: Point,
        radius: f32,
        color: Color,
    },
    /// 光る点。
    Light {
        at: Point,
        radius: f32,
        color: Color,
    },
    Stroke {
        points: Vec<Point>,
        width: f32,
        color: Color,
    },
    Fill {
        points: Vec<Point>,
        color: Color,
    },
    /// 色の移り変わる面。`angle` (ラジアン) の向きへ、`from` から `to` に変わる。
    Shade {
        points: Vec<Point>,
        angle: f32,
        from: Color,
        to: Color,
    },
    /// 絵文字。`at` は左上。
    Text {
        at: Point,
        size: f32,
        text: &'static str,
    },
}

impl Shape {
    /// 向きを変えた長方形。
    pub(crate) fn bar(center: Point, width: f32, height: f32, angle: f32, color: Color) -> Self {
        let (w, h) = (width / 2., height / 2.);
        let corners = [(-w, -h), (w, -h), (w, h), (-w, h)];
        let points = corners.map(|(x, y)| center + Point::new(x, y).turned(angle));
        Self::Fill { points: points.to_vec(), color }
    }

    /// 光る線。まわりに薄く太い線を重ねる。
    pub(crate) fn glowing(points: Vec<Point>, width: f32, color: Color) -> [Self; 2] {
        let halo = Self::Stroke { points: points.clone(), width: width * 3.6, color: color.faded(0.24) };
        [halo, Self::Stroke { points, width, color }]
    }
}

/// 楕円の周り。始めの点には戻らない。
pub(crate) fn ellipse(center: Point, rx: f32, ry: f32) -> Vec<Point> {
    const SIDES: usize = 28;
    let at = |n| std::f32::consts::TAU * n as f32 / SIDES as f32;
    (0..SIDES).map(|n| center + Point::new(at(n).cos() * rx, at(n).sin() * ry)).collect()
}

/// 始めの点に戻る輪。
pub(crate) fn ring(center: Point, radius: f32) -> Vec<Point> {
    let mut points = ellipse(center, radius, radius);
    points.push(points[0]);
    points
}

/// 制御点 2 つの曲線。
pub(crate) fn curve(from: Point, a: Point, b: Point, to: Point, steps: usize) -> Vec<Point> {
    let at = |n: usize| {
        let t = n as f32 / steps as f32;
        let s = 1. - t;
        from * (s * s * s) + a * (3. * s * s * t) + b * (3. * s * t * t) + to * (t * t * t)
    };
    (0..=steps).map(at).collect()
}

/// 角の数だけ尖った星。`angle` は、初めの角の向き。
pub(crate) fn star(center: Point, tips: usize, outer: f32, inner: f32, angle: f32) -> Vec<Point> {
    let step = std::f32::consts::PI / tips as f32;
    let corner = |n: usize| {
        let radius = if n.is_multiple_of(2) { outer } else { inner };
        center + Point::toward(angle + step * n as f32, radius)
    };
    (0..tips * 2).map(corner).collect()
}

/// 太さの変わる帯。`half` は、始め (0) から終わり (1) までの、幅の半分。
pub(crate) fn ribbon(spine: &[Point], half: impl Fn(f32) -> f32) -> Vec<Point> {
    let last = spine.len().saturating_sub(1);
    let side = |n: usize, to: f32| {
        let along = spine[(n + 1).min(last)] - spine[n.saturating_sub(1)];
        let across = Point::new(-along.y, along.x) * (1. / along.length().max(f32::EPSILON));
        spine[n] + across * (half(n as f32 / last.max(1) as f32) * to)
    };
    let there = (0..spine.len()).map(|n| side(n, 1.));
    there.chain((0..spine.len()).rev().map(|n| side(n, -1.))).collect()
}

/// 折れ線の、長さで測った `from` から `to` (0 から 1) まで。
pub(crate) fn part_of(line: &[Point], from: f32, to: f32) -> Vec<Point> {
    let lengths: Vec<_> = line.windows(2).map(|ends| (ends[1] - ends[0]).length()).collect();
    let whole: f32 = lengths.iter().sum();
    let (from, to) = (from * whole, to * whole);
    let (mut out, mut passed) = (Vec::new(), 0.);
    for (ends, length) in line.windows(2).zip(lengths) {
        let (begin, end) = (passed, passed + length);
        passed = end;
        if end < from || begin > to || length <= 0. {
            continue;
        }
        let at = |d: f32| ends[0] + (ends[1] - ends[0]) * ((d - begin) / length).clamp(0., 1.);
        if out.is_empty() {
            out.push(at(from));
        }
        out.push(at(to));
    }
    out
}
