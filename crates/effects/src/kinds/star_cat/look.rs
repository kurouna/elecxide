//! 星空の猫を描く。輪郭の光を先に引き、その上から毛皮を重ねるので、体は継ぎ目の無い 1 つの影絵になる。

use std::f32::consts::FRAC_PI_2;

use style::Color;

use super::pose::{LEGS, Pose, SPINE, TAIL, knee};
use super::{DUST_TICKS, Going, StarCat, ease_both};
use crate::Scene;
use crate::shape::{Point, Shape, ellipse, ribbon, star};
use crate::tools::motion::{Tone, between, mixed, shown};

/// 毛皮の上と下。
const NIGHT: [Color; 2] = [Color(0x1d18_58ff), Color(0x7a3c_b8ff)];
/// 眠って三日月になったとき。
const MOON: [Color; 2] = [Color(0xfff3_c4ff), Color(0xf0b9_48ff)];
const RIM: Tone = Tone(0xa9cc_ffff, 0x3a2f_86ff);
const MOON_RIM: Tone = Tone(0xfff7_d8ff, 0xb877_10ff);
const EYE: Color = Color(0x8ff6_ffff);
const PUPIL: Color = Color(0x1410_3aff);
const GOLD: Color = Color(0xffdf_7aff);
const PINK: Color = Color(0xff9f_c8ff);
const INK: Color = Color(0x8a5a_18ff);
/// 星屑と、奥の星。
const DUST: [Tone; 4] = [
    Tone(0xffe9_a0ff, 0xd99a_00ff),
    Tone(0xa4f4_ffff, 0x1c9c_d8ff),
    Tone(0xffb4_e4ff, 0xd85c_b0ff),
    Tone(0xffff_ffff, 0x6a5c_d8ff),
];
/// 奥の星を 1 つずつ置く升。
const CELL: f32 = 6.;
/// 渡る間に流れる星屑。
const STREAM: u32 = 46;

/// 足の骨 1 本の長さと、付け根から先への太さの半分。
const BONE: f32 = 9.2;
const LEG: (f32, f32) = (3.3, 2.1);
/// 頭の大きさの半分。
const HEAD: Point = Point::new(9.8, 8.7);

/// 整数から、0 から 1 の散らばった数を 2 つ作る。同じ升には、いつも同じ星がある。
fn scattered(x: i32, y: i32) -> (f32, f32) {
    let mut n = (x as u32).wrapping_mul(0x9e37_79b9) ^ (y as u32).wrapping_mul(0x85eb_ca6b);
    n = (n ^ n >> 15).wrapping_mul(0x2c1b_3c6d);
    n = (n ^ n >> 12).wrapping_mul(0x297a_2d39);
    n ^= n >> 15;
    ((n & 0xffff) as f32 / 65536., (n >> 16) as f32 / 65536.)
}

pub(super) fn draw(cat: &StarCat, scene: &Scene, out: &mut Vec<Shape>) {
    let is_light = scene.is_light();
    let pose = cat.pose();
    let body = Body { cat, pose: &pose, is_light, strength: cat.presence(), moon: ease_both(cat.curl) };
    body.glow(out);
    dust(cat, is_light, out);
    if body.strength > 0. {
        body.fur(out);
        body.sky(out);
        body.face(out);
    }
    if let Going::Warp { from, t } = cat.going {
        stream(cat, from, t, is_light, out);
    }
}

fn dust(cat: &StarCat, is_light: bool, out: &mut Vec<Shape>) {
    for (n, dust) in cat.dust.iter().enumerate() {
        let left = 1. - dust.age / DUST_TICKS;
        let color = DUST[n % DUST.len()].on(is_light).faded(left);
        let size = (1. + 2.2 * left) * cat.unit;
        out.push(Shape::Mist { at: dust.at, radius: size * 2., color: color.faded(0.5) });
        out.push(Shape::Fill { points: star(dust.at, 4, size, size * 0.3, dust.age * 0.06), color });
    }
}

fn stream(cat: &StarCat, from: Point, t: f32, is_light: bool, out: &mut Vec<Shape>) {
    let u = cat.unit;
    for n in 0..STREAM {
        let (a, b) = (scattered(n as i32, 7), scattered(n as i32, 31));
        let spot = Point::new((b.0 - 0.5) * 38., -4. - b.1 * 32.);
        let at = cat.stream(from, t, a, spot);
        let back = cat.stream(from, t - 0.07, a, spot);
        let strength = shown(t, 0.15, 0.82);
        let color = DUST[n as usize % DUST.len()].on(is_light).faded(strength);
        if (at - back).length() > 2. * u {
            let points = ribbon(&[back, at], |s| 1.1 * u * s);
            out.push(Shape::Fill { points, color: color.faded(0.5) });
        }
        let size = (1.2 + 2. * a.1) * u;
        if n % 5 == 0 {
            out.push(Shape::Mist { at, radius: 9. * u, color: color.faded(0.5) });
        }
        out.push(Shape::Fill { points: star(at, 4, size * 1.5, size * 0.4, a.0 * 3. + t * 4.), color });
    }
}

/// いちばん上と下。
fn range<'a>(points: impl Iterator<Item = &'a Point>) -> (f32, f32) {
    points.fold((f32::MAX, f32::MIN), |(top, bottom), p| (top.min(p.y), bottom.max(p.y)))
}

struct Body<'a> {
    cat: &'a StarCat,
    pose: &'a Pose,
    is_light: bool,
    strength: f32,
    /// 三日月になっている度合い。
    moon: f32,
}

impl Body<'_> {
    fn place(&self, p: Point) -> Point {
        self.cat.place(p)
    }

    /// 頭の真ん中からの位置。
    fn on_head(&self, x: f32, y: f32) -> Point {
        // 丸まると、頭も傾く
        self.place(self.pose.head + Point::new(x, y).turned(0.75 * self.moon))
    }

    fn glow(&self, out: &mut Vec<Shape>) {
        let u = self.cat.unit;
        let rim = mixed(RIM.on(self.is_light), MOON_RIM.on(self.is_light), self.moon);
        let middle = self.place((self.pose.spine[1] + self.pose.spine[SPINE - 2]) * 0.5);
        let faint = (0.2 + 0.25 * self.moon) * self.strength;
        out.push(Shape::Mist { at: middle, radius: 27. * u, color: rim.faded(faint) });
        // 尻尾の先は、彗星のように光る
        let tip = self.cat.tail[TAIL - 1].0;
        let bright = 0.75 * self.strength * (1. - self.moon);
        out.push(Shape::Mist { at: tip, radius: 11. * u, color: DUST[1].on(self.is_light).faded(bright) });
    }

    fn tail(&self) -> [Vec<Point>; 2] {
        let u = self.cat.unit;
        let line = self.cat.tail.map(|(at, _)| at);
        // 眠ると、三日月の先のように細くなる
        let thick = |s: f32| {
            let (awake, asleep) = (2.9 - 0.9 * s, 4.6 * (1. - s).powf(0.8));
            (awake + (asleep - awake) * self.moon).max(0.3) * u
        };
        [ribbon(&line, thick), ellipse(line[TAIL - 1], thick(1.), thick(1.))]
    }

    /// 奥から順の、体の部分の輪郭。
    fn parts(&self) -> Vec<Vec<Point>> {
        let (pose, u) = (self.pose, self.cat.unit);
        let mut parts = self.tail().to_vec();
        let back: Vec<_> = pose.backbone().into_iter().map(|p| self.place(p)).collect();
        let (far, near) = (self.legs([0, 2]), self.legs([1, 3]));
        parts.extend(far);
        parts.push(ribbon(&back, |s| pose.girth_at(s) * u));
        for n in [0, SPINE - 1] {
            parts.push(ellipse(self.place(pose.spine[n]), pose.girth[n] * u, pose.girth[n] * u));
        }
        parts.extend(near);
        // 走ると、耳が後ろに倒れる
        let lean = self.ear_lean();
        for ear in [[(-8.6, -3.), (-7.4, -14.2), (-0.6, -7.8)], [(1.2, -7.8), (7.6, -14.2), (8.8, -3.)]] {
            let [a, b, c] = ear;
            let tip = self.on_head(b.0 + lean, b.1 - lean * 0.35);
            parts.push(vec![self.on_head(a.0, a.1), tip, self.on_head(c.0, c.1)]);
        }
        let head = ellipse(Point::default(), HEAD.x, HEAD.y);
        parts.push(head.iter().map(|p| self.on_head(p.x, p.y)).collect());
        parts
    }

    /// 走るほど、跳ぶほど、耳が後ろへ寝る。
    fn ear_lean(&self) -> f32 {
        -2.6 * self.cat.gait.speed.min(8.) / 8. - 2. * self.cat.flight
    }

    fn legs(&self, which: [usize; 2]) -> Vec<Vec<Point>> {
        let (pose, u) = (self.pose, self.cat.unit);
        // 丸まると、体の下にしまう
        let size = 1. - self.moon;
        if size < 0.05 {
            return Vec::new();
        }
        let leg = |n: usize| {
            let is_front = n >= LEGS / 2;
            let root = if is_front {
                pose.spine[SPINE - 1] + Point::new(-1., 2.)
            } else {
                pose.spine[0] + Point::new(1.5, 1.)
            };
            // 前足のひじは後ろに、後ろ足のひざは前に曲がる
            let bend = if is_front { -1. } else { 1. };
            let foot = pose.feet[n] + Point::new(0., -LEG.1);
            let joint = knee(root, foot, BONE, bend);
            let line = crate::shape::curve(root, joint, joint, foot, 7);
            let line: Vec<_> = line.into_iter().map(|p| self.place(p)).collect();
            let limb = ribbon(&line, |s| (LEG.0 + (LEG.1 - LEG.0) * s) * size * u);
            let paw = ellipse(self.place(foot + Point::new(0.9, 0.)), 2.9 * size * u, 2.2 * size * u);
            [limb, paw]
        };
        which.into_iter().flat_map(leg).collect()
    }

    fn fur(&self, out: &mut Vec<Shape>) {
        let parts = self.parts();
        let tall = range(parts.iter().flatten());
        self.coat(parts, tall, 1., out);
        // 座ると、尻尾は体の前に来る
        let front = between(self.cat.sit, 0.6, 1.) * (1. - self.moon);
        if front > 0. {
            self.coat(self.tail().to_vec(), tall, front, out);
        }
    }

    /// 縁の光と毛。色は部分ごとではなく、体全体 (`tall`) で上から下へ変わる。
    fn coat(&self, parts: Vec<Vec<Point>>, tall: (f32, f32), faint: f32, out: &mut Vec<Shape>) {
        let strength = self.strength * faint;
        let rim = mixed(RIM.on(self.is_light), MOON_RIM.on(self.is_light), self.moon).faded(strength);
        for part in &parts {
            let mut points = part.clone();
            points.push(part[0]);
            out.push(Shape::Stroke { points, width: 2. * self.cat.unit, color: rim });
        }
        let color = |y: f32| {
            let t = between(y, tall.0, tall.1.max(tall.0 + 1.));
            let [night, moon] = [NIGHT, MOON].map(|[from, to]| mixed(from, to, t));
            mixed(night, moon, self.moon).faded(strength)
        };
        for points in parts {
            let (top, bottom) = range(points.iter());
            out.push(Shape::Shade { points, angle: FRAC_PI_2, from: color(top), to: color(bottom) });
        }
    }

    /// 毛皮の奥に見える星。星は空にあり、体はその窓なので、動くと星が流れる。
    fn sky(&self, out: &mut Vec<Shape>) {
        let (pose, u) = (self.pose, self.cat.unit);
        let strength = self.strength * (1. - self.moon);
        if strength <= 0. {
            return;
        }
        let windows: Vec<_> =
            pose.spine.iter().zip(pose.girth).map(|(p, girth)| (self.place(*p), (girth - 1.4) * u)).collect();
        let reach = |pick: fn(Point) -> f32| {
            let low = windows.iter().fold(f32::MAX, |low, (p, r)| low.min(pick(*p) - r));
            let high = windows.iter().fold(f32::MIN, |high, (p, r)| high.max(pick(*p) + r));
            (low, high)
        };
        let (sky, cell) = (self.cat.sky, CELL * u);
        let cells = |(low, high): (f32, f32), from: f32| {
            ((low - from) / cell).floor() as i32..=((high - from) / cell).floor() as i32
        };
        for y in cells(reach(|p| p.y), sky.y) {
            for x in cells(reach(|p| p.x), sky.x) {
                let (a, b) = (scattered(x, y), scattered(x ^ 0x55, y.wrapping_add(101)));
                let at = sky + Point::new(x as f32 + a.0, y as f32 + a.1) * cell;
                if b.0 > 0.72 || !windows.iter().any(|(p, r)| (at - *p).length() < *r) {
                    continue;
                }
                let color = [Color::WHITE, GOLD, EYE, PINK][(b.0 * 100.) as usize % 4];
                let size = (0.45 + 0.75 * b.1 * b.1) * u;
                if b.1 > 0.86 {
                    let points = star(at, 4, size * 2.6, size * 0.55, 0.);
                    out.push(Shape::Fill { points, color: color.faded(strength) });
                } else {
                    let color = color.faded(strength * (0.55 + 0.45 * b.1));
                    out.push(Shape::Fill { points: star(at, 4, size, size * 0.7, 0.), color });
                }
            }
        }
    }

    fn face(&self, out: &mut Vec<Shape>) {
        let (cat, u) = (self.cat, self.cat.unit);
        let fade = |color: Color| color.faded(self.strength);
        let ink = fade(mixed(EYE, INK, self.moon));
        for ear in [[(-6.9, -6.), (-6.6, -11.4), (-3., -8.2)], [(3.6, -8.2), (6.8, -11.4), (7.2, -6.)]] {
            let lean = self.ear_lean();
            let [a, b, c] = ear;
            let tip = self.on_head(b.0 + lean * 0.8, b.1 - lean * 0.3);
            let points = vec![self.on_head(a.0, a.1), tip, self.on_head(c.0, c.1)];
            out.push(Shape::Fill { points, color: fade(PINK).faded(0.75) });
        }
        // 目は、いつもカーソルを追う
        let head = self.on_head(0., 0.);
        let way = cat.caret - head;
        let way = way * (1. / way.length().max(8. * u));
        let gaze = Point::new(way.x * cat.turn.signum(), way.y);
        let closed = cat.is_blinking() || cat.curl > 0.25;
        for x in [-3.3, 4.7] {
            if closed {
                let lid = |n: u8| {
                    let t = f32::from(n) / 6. * 2. - 1.;
                    self.on_head(x + 2.2 * t, 0.6 + 1.1 * (1. - t * t))
                };
                out.push(Shape::Stroke { points: (0..=6).map(lid).collect(), width: 1.2 * u, color: ink });
                continue;
            }
            let round = |at: Point, rx: f32, ry: f32| -> Vec<Point> {
                ellipse(at, rx, ry).iter().map(|p| self.on_head(p.x, p.y)).collect()
            };
            let at = Point::new(x, 0.2);
            out.push(Shape::Fill { points: round(at, 2.9, 3.1), color: fade(EYE) });
            // 駆けるときと跳ぶときは、瞳が開く
            let wide = 0.75 + 0.9 * (cat.gait.speed / 8.).min(1.).max(cat.flight);
            let pupil = at + Point::new(gaze.x * 1.1, gaze.y * 0.8);
            out.push(Shape::Fill { points: round(pupil, wide, 2.2), color: fade(PUPIL) });
            let shine = at + Point::new(0.9, -1.1);
            out.push(Shape::Fill { points: round(shine, 0.75, 0.75), color: fade(Color::WHITE) });
        }
        let nose = vec![self.on_head(0.1, 3.1), self.on_head(1.5, 3.1), self.on_head(0.8, 4.)];
        out.push(Shape::Fill { points: nose, color: fade(PINK) });
        for (from, to) in [
            ((-5.5, 3.), (-12.5, 2.)),
            ((-5.3, 4.3), (-12., 5.)),
            ((7., 3.), (14., 2.)),
            ((6.8, 4.3), (13.5, 5.)),
        ] {
            let points = vec![self.on_head(from.0, from.1), self.on_head(to.0, to.1)];
            out.push(Shape::Stroke { points, width: 0.7 * u, color: ink.faded(0.6) });
        }
        // 額の三日月
        let mark = |from: f32, to: f32, far: f32, shift: f32| {
            (0..=8).map(move |n| {
                let p = Point::toward(from + (to - from) * n as f32 / 8., far);
                (p.x + 0.9 + shift, p.y - 5.2)
            })
        };
        let moon = mark(0.5, 5.2, 2.2, 0.).chain(mark(4.9, 0.8, 1.7, 0.9));
        let points = moon.map(|(x, y)| self.on_head(x, y)).collect();
        out.push(Shape::Fill { points, color: fade(GOLD).faded(1. - self.moon) });
    }
}
