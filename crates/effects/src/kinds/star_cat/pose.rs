//! 星空の猫の姿勢。背骨、頭、足先、尻尾の休む所を、右向きの体の座標で決める。
//!
//! 原点は体の真下の地面、上が負。絵の差し替えではなく、歩く速さや跳ぶ高さから毎回求めるので、どの姿勢の間もつながる。

use std::f32::consts::{PI, TAU};

use crate::shape::{Point, curve};
use crate::tools::motion::between;

/// 背骨の節。腰から肩へ。
pub(super) const SPINE: usize = 6;
/// 尻尾の節。付け根から先へ。
pub(super) const TAIL: usize = 10;
/// 足。奥の後ろ、手前の後ろ、奥の前、手前の前。
pub(super) const LEGS: usize = 4;

/// 歩くときと駆けるときの、足の順番 (1 周のうちのずれ)。
const WALK: [f32; LEGS] = [0., 0.5, 0.25, 0.75];
const GALLOP: [f32; LEGS] = [0., 0.1, 0.5, 0.62];
/// 1 周のうち、足が地面に着いている割合。
const GROUNDED: f32 = 0.58;
/// この速さで、すっかり駆け足になる。
const RUN: f32 = 7.;

const fn p(x: f32, y: f32) -> Point {
    Point::new(x, y)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pose {
    pub spine: [Point; SPINE],
    /// 背骨の節ごとの、胴の太さの半分。
    pub girth: [f32; SPINE],
    pub head: Point,
    pub feet: [Point; LEGS],
    pub tail: [Point; TAIL],
}

/// 足の運び。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Gait {
    /// 1 コマに進む長さ。
    pub speed: f32,
    /// 1 周を 1 と数える。
    pub phase: f32,
}

impl Gait {
    fn run(self) -> f32 {
        between(self.speed, 2., RUN)
    }

    /// 前と後ろに、どこまで足を出すか。
    fn stride(self) -> f32 {
        4.5 + 7.5 * self.run()
    }

    /// 1 コマ進める。地面に着いた足が滑らないように、進んだ長さから決める。
    pub fn step(&mut self) {
        self.phase = (self.phase + self.speed * GROUNDED / (2. * self.stride())).fract();
    }

    fn foot(self, n: usize) -> Point {
        let base = [p(-10., 0.), p(-13., 0.), p(11., 0.), p(8., 0.)][n];
        let late = WALK[n] + (GALLOP[n] - WALK[n]) * self.run();
        let t = (self.phase + late).fract();
        let size = between(self.speed, 0., 0.8);
        let (reach, lift) = (self.stride() * size, (3. + 4. * self.run()) * size);
        base + if t < GROUNDED {
            p(reach * (1. - 2. * t / GROUNDED), 0.)
        } else {
            let t = (t - GROUNDED) / (1. - GROUNDED);
            p(-reach * (PI * t).cos(), -lift * (PI * t).sin())
        }
    }
}

fn tail(from: Point, a: Point, b: Point, to: Point) -> [Point; TAIL] {
    let line = curve(from, a, b, to, TAIL - 1);
    std::array::from_fn(|n| line[n])
}

fn spine(at: impl Fn(f32) -> Point) -> [Point; SPINE] {
    std::array::from_fn(|n| at(n as f32 / (SPINE - 1) as f32))
}

/// 立つ、歩く、駆ける。
pub(super) fn on_foot(gait: Gait) -> Pose {
    let run = gait.run();
    let swing = (gait.phase * TAU).sin();
    // 駆けるときは、背中を丸めては伸ばす
    let long = 1. + 0.13 * run * swing;
    let arch = 1.2 - 4.2 * run * swing;
    let bob = (0.7 + 1.6 * run) * between(gait.speed, 0., 0.8) * (gait.phase * TAU * (2. - run)).cos();
    let back = spine(|t| p((-12. + 22. * t) * long, -16. - arch * (PI * t).sin() + bob));
    let upright = tail(back[0] + p(-4., -2.), p(-25., -18.), p(-27., -32.), p(-19., -40.));
    let streaming = tail(back[0] + p(-4., -2.), p(-26., -24.), p(-34., -14.), p(-44., -20.));
    Pose {
        spine: back,
        girth: [6.6, 7.4, 7.5, 7.2, 6.8, 5.8],
        head: back[SPINE - 1] + p(9.5 + 2. * run, -9. + 3.5 * run),
        feet: std::array::from_fn(|n| gait.foot(n)),
        tail: std::array::from_fn(|n| upright[n] + (streaming[n] - upright[n]) * run),
    }
}

/// 跳んでいる。`t` は、踏み切り (0) から着地 (1) まで。
pub(super) fn in_air(t: f32) -> Pose {
    let land = between(t, 0.45, 1.);
    let to = |a: Point, b: Point| a + (b - a) * land;
    let back = spine(|t| p(-14. + 27. * t, -16. - 1.5 * (PI * t).sin()));
    Pose {
        spine: back,
        girth: [6., 6.6, 6.8, 6.8, 6.4, 5.6],
        head: back[SPINE - 1] + p(10.5, -6.),
        feet: [
            to(p(-25., -7.), p(-4., -3.)),
            to(p(-28., -9.), p(-8., -2.)),
            to(p(24., -13.), p(19., 1.)),
            to(p(22., -9.), p(16., 1.)),
        ],
        tail: tail(back[0] + p(-4., -2.), p(-26., -26.), p(-34., -18.), p(-42., -26.)),
    }
}

/// 座って、尻尾を前に巻く。
pub(super) fn sitting() -> Pose {
    Pose {
        spine: [p(-6., -8.5), p(-5., -12.), p(-3., -15.), p(-0.5, -17.5), p(2., -19.5), p(4., -21.)],
        girth: [8.8, 9., 8.4, 7.6, 6.8, 6.],
        head: p(8.5, -31.),
        feet: [p(0., 0.), p(3., 0.), p(9.5, 0.), p(6.5, 0.)],
        tail: tail(p(-13., -4.), p(-25., 1.), p(-10., 5.), p(13., 1.)),
    }
}

/// 眠って、三日月になる。胴が下の弧、尻尾が上の先。
pub(super) fn curled() -> Pose {
    let center = p(0., -17.);
    let arc = |degrees: f32, far: f32| center + Point::toward(degrees.to_radians(), far);
    Pose {
        spine: spine(|t| arc(190. - 155. * t, 11.)),
        girth: [4.6, 6.2, 7., 7., 6.4, 5.6],
        head: arc(14., 11.5),
        feet: [arc(120., 11.), arc(110., 11.), arc(60., 11.), arc(70., 11.)],
        tail: std::array::from_fn(|n| arc(192. + 92. * n as f32 / (TAIL - 1) as f32, 11. + 0.14 * n as f32)),
    }
}

impl Pose {
    /// 節の間をなめらかにつないだ背骨。
    pub fn backbone(&self) -> Vec<Point> {
        const FINE: usize = 4;
        let node = |n: isize| self.spine[n.clamp(0, SPINE as isize - 1) as usize];
        let at = |step: usize| {
            let (n, t) = ((step / FINE) as isize, (step % FINE) as f32 / FINE as f32);
            let [a, b, c, d] = [node(n - 1), node(n), node(n + 1), node(n + 2)];
            // 隣の節どうしを結ぶ向きを、節での向きにする
            let (out, into) = ((c - a) * 0.5, (d - b) * 0.5);
            let rest = (c - b) * 3. - out * 2. - into;
            let bend = (b - c) * 2. + out + into;
            b + (out + (rest + bend * t) * t) * t
        };
        (0..=(SPINE - 1) * FINE).map(at).collect()
    }

    /// 背骨の上の、`s` (0 から 1) での胴の太さの半分。
    pub fn girth_at(&self, s: f32) -> f32 {
        let at = s * (SPINE - 1) as f32;
        let n = (at as usize).min(SPINE - 2);
        self.girth[n] + (self.girth[n + 1] - self.girth[n]) * (at - n as f32)
    }

    /// `other` へ `t` だけ寄せた姿勢。
    pub fn toward(mut self, other: &Self, t: f32) -> Self {
        if t <= 0. {
            return self;
        }
        let all = |mine: &mut [Point], other: &[Point]| {
            mine.iter_mut().zip(other).for_each(|(a, b)| *a = *a + (*b - *a) * t);
        };
        all(&mut self.spine, &other.spine);
        all(&mut self.feet, &other.feet);
        all(&mut self.tail, &other.tail);
        all(std::slice::from_mut(&mut self.head), &[other.head]);
        self.girth.iter_mut().zip(&other.girth).for_each(|(a, b)| *a += (b - *a) * t);
        self
    }
}

/// 長さの決まった 2 本の骨で、付け根から足先まで届かせたときの、膝の位置。`side` は曲がる向き。
pub(super) fn knee(root: Point, foot: Point, bone: f32, side: f32) -> Point {
    let way = foot - root;
    let half = way * 0.5;
    let out = (bone * bone - half.dot(half)).max(0.).sqrt();
    let across = Point::new(way.y, -way.x) * (1. / way.length().max(f32::EPSILON));
    root + half + across * (out * side)
}
