//! ゴムのスライム。一続きの玉が前の玉を追い、溶け合って 1 つの体になる。跳べば伸び、細くなり、ちぎれて、着いて震える。

pub mod surface;

use crate::shape::{Point, Shape, ellipse};
use crate::tools::brief::{Crowd, Item, Kind, Look, Move, Pace};
use crate::tools::dice::Dice;
use crate::tools::motion::{Tone, between, mixed};
use style::Color;

/// 体をつくる玉の数。先頭がカーソルを追い、後ろは前の玉を追う。
const BEADS: usize = 7;
/// 先頭を引くばねの強さと、収まりやすさ。
const PULL: f32 = 0.3;
const DRAG: f32 = 0.6;
/// 後ろの玉が、前の玉との間を 1 コマで詰める割合。
const FOLLOW: f32 = 0.4;
/// 首がこれより細くなれば、ちぎれる。
const SNAP: f32 = 1.3;
/// 動きが無くなってから、溶けて消えるまで。
const MELT_TICKS: f32 = 20.;
/// 動いてから、必ず消えるまで。
const LIFE_TICKS: f32 = 64.;

const LIGHT: Tone = Tone(0xd6ff_7aff, 0xa6e8_3cff);
const DEEP: Tone = Tone(0x2fb8_4aff, 0x1f9a_3cff);
const EDGE: Tone = Tone(0xe8ff_c0ff, 0x1878_30ff);

/// 位置は `Item::at` からの差。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bead {
    at: Point,
    speed: Point,
    radius: f32,
}

#[derive(Debug)]
pub(crate) enum Slime {
    /// `is_calm` なら、打っている文字が読めるように薄くする。
    Body {
        beads: [Bead; BEADS],
        target: Point,
        is_calm: bool,
    },
    Drop {
        radius: f32,
    },
}

/// 1 本の首の玉の上限。
const NECK_MAX: usize = 2000;

/// 離れた玉の間を、細い首でつなぐ。首は、離れるほど細い。
fn joined(beads: &[(Point, f32); BEADS], unit: f32) -> Vec<(Point, f32)> {
    let mut balls = beads.to_vec();
    for ends in beads.windows(2) {
        let [(a, thick), (b, thin)] = [ends[0], ends[1]];
        let far = (b - a).length();
        // 引き伸ばされると、真ん中ほどやせる
        let waist = 1. / (1. + far / (26. * unit));
        let count = ((far / (2.2 * unit)) as usize).min(NECK_MAX);
        balls.extend((1..count).filter_map(|n| {
            let t = n as f32 / count as f32;
            let size = (thick + (thin - thick) * t) * (1. - (1. - waist) * (4. * t * (1. - t)).sqrt());
            (size > SNAP * unit).then_some((a + (b - a) * t, size))
        }));
    }
    balls
}

impl Kind for Slime {
    fn born(go: &Move, crowd: &mut Crowd<Self>, dice: &mut Dice) {
        let u = go.look.unit;
        // 体は 1 つ。もう居れば、次の行き先を教えるだけ
        let mut is_here = false;
        for item in crowd.iter_mut() {
            if let Self::Body { target, is_calm, .. } = &mut item.kind {
                *target = go.to - item.at;
                *is_calm = go.pace != Pace::Jump;
                (item.age, is_here) = (0, true);
            }
        }
        if !is_here {
            let bead = |n: usize| {
                let radius = (6.2 - 0.5 * n as f32) * u;
                Bead { at: go.from - go.to, speed: Point::default(), radius }
            };
            let kind = Self::Body {
                beads: std::array::from_fn(bead),
                target: Point::default(),
                is_calm: go.pace != Pace::Jump,
            };
            crowd.add(Item::new(kind, go.to, LIFE_TICKS));
        }
        let drops = match go.pace {
            Pace::Held => 0,
            Pace::Step => 2,
            Pace::Jump => 9,
        };
        for _ in 0..drops {
            let heading = go.angle() + dice.around(1.9);
            let speed = Point::toward(heading, dice.between(0.8, 3.4)) + Point::new(0., -1.6);
            let t = if go.pace == Pace::Jump { dice.between(0., 1.) } else { 1. };
            let kind = Self::Drop { radius: dice.between(1.3, 2.9) * u };
            crowd.add(Item::new(kind, go.along(t), dice.between(20., 34.)).moving(speed * u).after(t * 9.));
        }
    }

    fn step(item: &mut Item<Self>, look: &Look) {
        match &mut item.kind {
            Self::Body { beads, target, .. } => {
                let [head, rest @ ..] = beads;
                head.speed = (head.speed + (*target - head.at) * PULL) * DRAG;
                head.at = head.at + head.speed;
                let mut ahead = head.at;
                for bead in rest {
                    bead.speed = (ahead - bead.at) * FOLLOW;
                    bead.at = bead.at + bead.speed;
                    ahead = bead.at;
                }
            }
            Self::Drop { .. } => item.speed = item.speed * 0.98 + Point::new(0., 0.17 * look.unit),
        }
    }

    fn shapes(item: &Item<Self>, look: &Look, out: &mut Vec<Shape>) {
        let (at, u) = (item.at, look.unit);
        let (light, deep) = (LIGHT.on(look.is_light), DEEP.on(look.is_light));
        let down = std::f32::consts::FRAC_PI_2;
        match &item.kind {
            Self::Body { beads, is_calm, .. } => {
                let melted = between(item.age as f32, item.life as f32 - MELT_TICKS, item.life as f32);
                // 速い玉は、動く向きに伸びて細くなる。体の重さは変わらない
                let size = |bead: &Bead| {
                    let thin = 1. / (1. + bead.speed.length() / (34. * u)).sqrt();
                    bead.radius * thin * (1. - melted).sqrt()
                };
                let balls = joined(&beads.each_ref().map(|bead| (bead.at, size(bead))), u);
                let strength = (1. - 0.5 * melted) * if *is_calm { 0.6 } else { 1. };
                for mut edge in surface::around(&balls, u) {
                    edge.iter_mut().for_each(|p| *p = at + *p);
                    out.push(Shape::Shade {
                        points: edge.clone(),
                        angle: down,
                        from: light.faded(0.5 * strength),
                        to: deep.faded(0.5 * strength),
                    });
                    edge.extend(edge.first().copied());
                    let color = EDGE.on(look.is_light).faded(0.8 * strength);
                    out.push(Shape::Stroke { points: edge, width: 1.1 * u, color });
                }
                // 濡れた照り
                let (head, radius) = balls[0];
                let shine = at + head + Point::new(-0.34, -0.42) * radius;
                let color = Color::WHITE.faded(0.85 * strength);
                out.push(Shape::Fill { points: ellipse(shine, radius * 0.26, radius * 0.16), color });
            }
            Self::Drop { radius } => {
                let radius = radius * item.left().sqrt();
                // 速いほど、進む向きに長い
                let (long, angle) = (1. + item.speed.length() * 0.09 / u, item.speed.angle());
                let turned = |p: Point| at + p.turned(angle);
                let points = ellipse(Point::default(), radius * long, radius / long.sqrt());
                let points = points.into_iter().map(turned).collect();
                out.push(Shape::Fill { points, color: mixed(light, deep, 0.35).faded(0.85) });
                let shine = at - Point::new(0.3, 0.35) * radius;
                out.push(Shape::Fill {
                    points: ellipse(shine, radius * 0.25, radius * 0.25),
                    color: Color::WHITE.faded(0.8),
                });
            }
        }
    }
}
