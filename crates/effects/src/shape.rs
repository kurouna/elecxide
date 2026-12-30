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

/// 奥のものから順に描く。
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// 光る点。`glow` は、まわりににじむ幅。
    Light {
        at: Point,
        radius: f32,
        glow: f32,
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
