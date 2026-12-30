//! 光の粒。カーソルの所ではじけ、通った跡にも散る。

use constants::effects::{LIGHT_BACKGROUND, PARTICLES_MAX};
use style::Color;

use crate::dice::Dice;
use crate::shape::{Point, Shape};
use crate::stage::Next;
use crate::{Effect, Scene};

const ON_DARK: &[Color] = &[
    Color(0xfff7_edff),
    Color(0xffed_d5ff),
    Color(0xfef3_c7ff),
    Color(0xfde6_8aff),
    Color(0x34d3_99ff),
    Color(0x60a5_faff),
    Color(0xffff_ffff),
];

/// 白い地でも見える色。
const ON_LIGHT: &[Color] = &[
    Color(0x38bd_f8ff),
    Color(0x34d3_99ff),
    Color(0xa78b_faff),
    Color(0xfbbf_24ff),
    Color(0xf472_b6ff),
    Color(0x2dd4_bfff),
    Color(0xfb71_85ff),
];

/// 続けて動いたと見なす間。
const REPEAT_TICKS: u32 = 3;

#[derive(Debug)]
struct Particle {
    at: Point,
    speed: Point,
    /// 残りの長さと、始めの長さ。
    life: f32,
    full: f32,
    size: f32,
    color: Color,
    glows: bool,
}

#[derive(Debug)]
pub(crate) struct LightParticle {
    particles: Vec<Particle>,
    /// 前に散らしてからの長さ。
    rested: u32,
}

impl Default for LightParticle {
    fn default() -> Self {
        Self { particles: Vec::new(), rested: u32::MAX }
    }
}

impl Effect for LightParticle {
    fn moved(&mut self, scene: &Scene, from: Point, to: Point, dice: &mut Dice) {
        // 押しっぱなしの間は数を減らす
        let is_repeat = self.rested < REPEAT_TICKS;
        self.rested = 0;
        let colors = if scene.background.luminance() > LIGHT_BACKGROUND { ON_LIGHT } else { ON_DARK };
        let burst = (0..if is_repeat { 3 } else { 15 }).map(|_| (to, 1.));
        let trail = to - from;
        let count = if trail.length() < 2. {
            0
        } else {
            ((trail.length() / if is_repeat { 4. } else { 2. }) as usize + 3).min(30)
        };
        let trail = (0..count).map(|n| (from + trail * (n as f32 / count as f32), 0.5));
        for (at, strength) in burst.chain(trail) {
            if self.particles.len() >= PARTICLES_MAX || !scene.pane.contains(at, 0.) {
                continue;
            }
            let is_burst = strength == 1.;
            let jitter = if is_burst { 0. } else { 6. };
            let life = dice.between(15., 40.);
            let speed = if is_burst { dice.between(1., 5.) } else { dice.between(0., 2.) };
            self.particles.push(Particle {
                at: at + Point::new(dice.around(jitter), dice.around(jitter)),
                speed: Point::toward(dice.angle(), speed),
                life,
                full: life,
                size: if is_burst { dice.between(1.5, 4.) } else { dice.between(1., 2.5) },
                color: dice.pick(colors),
                glows: !is_repeat && (is_burst || dice.between(0., 1.) > 0.5),
            });
        }
    }

    fn scrolled(&mut self, by: Point) {
        self.particles.iter_mut().for_each(|p| p.at = p.at + by);
    }

    fn tick(&mut self, _: &Scene, ticks: u32) -> Next {
        self.rested = self.rested.saturating_add(ticks);
        // 減る速さが決まっているので、進めた先を 1 度に求められる
        let slowed = 0.95f32.powi(ticks.min(1000) as i32);
        for p in &mut self.particles {
            p.at = p.at + p.speed * ((1. - slowed) / (1. - 0.95));
            p.speed = p.speed * slowed;
            p.life -= ticks as f32;
        }
        self.particles.retain(|p| p.life > 0.);
        if self.particles.is_empty() { Next::Stop } else { Next::Frame }
    }

    fn shapes(&self, _: &Scene, out: &mut Vec<Shape>) {
        for p in &self.particles {
            let left = p.life / p.full;
            let (size, color) = (p.size * left, p.color.faded(left));
            if p.glows && left < 0.4 {
                // 消え際に、ひし形にきらめく
                let corners = [(0., -2.), (1., 0.), (0., 2.), (-1., 0.)];
                let points = corners.map(|(x, y)| p.at + Point::new(x, y) * size).to_vec();
                out.push(Shape::Fill { points, color });
            } else {
                let glow = if p.glows { 10. * left } else { 0. };
                out.push(Shape::Light { at: p.at, radius: size, glow, color });
            }
        }
    }
}
