//! 奥行きのある形を、平らな画面に写す。

use std::ops::{Add, Mul};

use crate::shape::Point;

/// 見る目から形の真ん中までの遠さ。形の大きさを 1 とする。
const DISTANCE: f32 = 4.;

/// `z` は、手前が負。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Solid {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Solid {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// 横の軸、縦の軸、奥行きの軸の順に回す。
    pub fn turned(self, pitch: f32, yaw: f32, roll: f32) -> Self {
        let (sin, cos) = pitch.sin_cos();
        let (y, z) = (self.y * cos - self.z * sin, self.y * sin + self.z * cos);
        let (sin, cos) = yaw.sin_cos();
        let (x, z) = (self.x * cos + z * sin, z * cos - self.x * sin);
        let Point { x, y } = Point::new(x, y).turned(roll);
        Self { x, y, z }
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// 遠いものほど小さく写す。
    pub fn flat(self) -> Point {
        Point::new(self.x, self.y) * (DISTANCE / (DISTANCE + self.z).max(0.5))
    }
}

impl Add for Solid {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Mul<f32> for Solid {
    type Output = Self;

    fn mul(self, by: f32) -> Self {
        Self::new(self.x * by, self.y * by, self.z * by)
    }
}
