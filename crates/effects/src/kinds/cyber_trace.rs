//! 電気の跡。輪と火花が広がり、離れた所へ跳ぶと稲妻でつなぐ。

use constants::effects::PARTICLES_MAX;
use style::Color;

use crate::dice::Dice;
use crate::shape::{Point, Shape, ring};
use crate::stage::Next;
use crate::{Effect, Scene};

const BLUE: Color = Color(0x2288_ffff);
const CYAN: Color = Color(0x00cc_ffff);
const VIOLET: Color = Color(0x7755_ffff);
const WHITE: Color = Color(0xffff_ffff);
const COLORS: &[Color] = &[BLUE, CYAN, VIOLET];

/// これより長く動けば、跳んだと見なす。
const JUMP: f32 = 25.;
/// 続けて動いたと見なす間と、火花だけにするまでの回数。
const REPEAT_TICKS: u32 = 5;
const REPEATS: u32 = 4;

#[derive(Debug)]
enum Kind {
    Ring {
        from: f32,
        to: f32,
        width: f32,
    },
    Spark {
        size: f32,
    },
    Shard {
        angle: f32,
        width: f32,
        height: f32,
    },
    /// 稲妻。点は `at` からの差。
    Arc {
        points: Vec<Point>,
        width: f32,
    },
    /// 上へ流れる光の帯。
    Beam {
        width: f32,
    },
}

#[derive(Debug)]
struct Particle {
    kind: Kind,
    at: Point,
    speed: Point,
    life: f32,
    full: f32,
    color: Color,
}

#[derive(Debug)]
pub(crate) struct CyberTrace {
    particles: Vec<Particle>,
    rested: u32,
    repeats: u32,
}

impl Default for CyberTrace {
    fn default() -> Self {
        Self { particles: Vec::new(), rested: u32::MAX, repeats: 0 }
    }
}

impl CyberTrace {
    fn put(&mut self, kind: Kind, at: Point, speed: Point, life: f32, color: Color) {
        if self.particles.len() < PARTICLES_MAX {
            self.particles.push(Particle { kind, at, speed, life, full: life, color });
        }
    }
}

/// `to` までの折れ線。点は `to` からの差。
fn lightning(from: Point, to: Point, dice: &mut Dice) -> Vec<Point> {
    const SEGMENTS: usize = 6;
    let line = to - from;
    let across = Point::new(-line.y, line.x) * (1. / line.length().max(1.));
    let width = (line.length() * 0.35).min(28.);
    let at = |n: usize| {
        let bend = if n == 0 || n == SEGMENTS { 0. } else { dice.around(width) };
        line * (n as f32 / SEGMENTS as f32 - 1.) + across * bend
    };
    (0..=SEGMENTS).map(at).collect()
}

impl Effect for CyberTrace {
    fn moved(&mut self, _: &Scene, from: Point, to: Point, dice: &mut Dice) {
        self.repeats = if self.rested < REPEAT_TICKS { self.repeats + 1 } else { 0 };
        self.rested = 0;
        let still = Point::default();
        let scattered = |dice: &mut Dice, by| to + Point::new(dice.around(by), dice.around(by));
        if self.repeats > REPEATS {
            for _ in 0..2 {
                let (at, speed) = (scattered(dice, 4.), Point::new(dice.around(3.), dice.around(3.)));
                self.put(Kind::Spark { size: 3. }, at, speed, 8., CYAN);
            }
            return;
        }
        let is_jump = (to - from).length() > JUMP;
        let (reach, width, color) = if is_jump { (52., 2.5, CYAN) } else { (26., 2., BLUE) };
        self.put(Kind::Ring { from: 3., to: reach, width }, to, still, 32., color);
        if is_jump {
            self.put(Kind::Ring { from: 0., to: 34., width: 1.5 }, to, still, 22., VIOLET);
            let arc = Kind::Arc { points: lightning(from, to, dice), width: dice.between(0.8, 1.8) };
            let (life, color) = (dice.between(12., 18.), dice.pick(COLORS));
            self.put(arc, to, still, life, color);
            let beam = Kind::Beam { width: dice.between(50., 110.) };
            self.put(beam, to, Point::new(0., -2.5), 18., CYAN);
        }
        let sparks = if is_jump { 7 } else { 4 };
        for n in 0..sparks {
            let angle = std::f32::consts::TAU * n as f32 / sparks as f32 + dice.between(0., 0.9);
            let speed = Point::toward(angle, dice.between(2., 6.5));
            let (at, life) = (scattered(dice, 5.), dice.between(12., 27.));
            let kind = Kind::Spark { size: dice.between(3., 7.) };
            self.put(kind, at, speed, life, dice.pick(COLORS));
        }
        for _ in 0..if is_jump { 4 } else { 2 } {
            let angle = dice.angle();
            let speed = Point::toward(angle, dice.between(1.5, 5.));
            let (at, life) = (scattered(dice, 10.), dice.between(10., 24.));
            let kind = Kind::Shard { angle, width: dice.between(12., 32.), height: dice.between(2., 5.) };
            self.put(kind, at, speed, life, dice.pick(COLORS));
        }
    }

    fn scrolled(&mut self, by: Point) {
        self.particles.iter_mut().for_each(|p| p.at = p.at + by);
    }

    fn tick(&mut self, _: &Scene, ticks: u32) -> Next {
        self.rested = self.rested.saturating_add(ticks);
        for p in &mut self.particles {
            p.at = p.at + p.speed * ticks as f32;
            p.life -= ticks as f32;
        }
        self.particles.retain(|p| p.life > 0.);
        if self.particles.is_empty() { Next::Stop } else { Next::Frame }
    }

    fn shapes(&self, scene: &Scene, out: &mut Vec<Shape>) {
        for p in &self.particles {
            let left = p.life / p.full;
            let (color, core) = (p.color.faded(left), WHITE.faded(left * 0.8));
            match &p.kind {
                Kind::Ring { from, to, width } => {
                    let points = ring(p.at, from + (to - from) * (1. - left));
                    let halo = Shape::Stroke {
                        points: points.clone(),
                        width: width * left * 4.,
                        color: p.color.faded(left * 0.2),
                    };
                    out.extend([halo, Shape::Stroke { points, width: (width * left).max(0.5), color }]);
                }
                Kind::Spark { size } => {
                    let radius = (size * left + 1.5).max(2.5) / 2.;
                    out.push(Shape::Light { at: p.at, radius, glow: 8. * left, color });
                    out.push(Shape::Light { at: p.at, radius: radius * 0.45, glow: 0., color: core });
                }
                Kind::Shard { angle, width, height } => {
                    out.push(Shape::bar(p.at, width * left, *height, *angle, color));
                }
                Kind::Arc { points, width } => {
                    let points: Vec<_> = points.iter().map(|q| p.at + *q).collect();
                    let halo = p.color.faded(left * 0.4);
                    out.push(Shape::Stroke { points: points.clone(), width: width * 3.5, color: halo });
                    out.push(Shape::Stroke { points, width: *width, color: core });
                }
                Kind::Beam { width } => {
                    let height = (scene.line_height * left * left).max(0.5);
                    out.push(Shape::bar(p.at, *width, height, 0., p.color.faded(left * 0.5)));
                }
            }
        }
    }
}
