//! 光の粒。カーソルからこぼれた光が、風に乗って渦を巻き、またたいて消える。跳ぶと、彗星が先に走る。

use crate::shape::{Point, Shape, star};
use crate::tools::brief::{Crowd, Item, Kind, Look, Move, Pace};
use crate::tools::dice::Dice;
use crate::tools::motion::{Tone, breeze, eased, shown};

const COLORS: &[Tone] = &[
    Tone(0xfff3_c4ff, 0xd988_00ff),
    Tone(0xffd9_7aff, 0xe06c_00ff),
    Tone(0x9be8_ffff, 0x0a86_c8ff),
    Tone(0xa9f5_d0ff, 0x0a97_6cff),
    Tone(0xd9c6_ffff, 0x7a4f_d8ff),
    Tone(0xffff_ffff, 0xd946_8cff),
];
const COMET: Tone = Tone(0xfff6_dcff, 0xf0a0_10ff);

#[derive(Debug)]
pub(crate) enum LightParticle {
    /// 漂う粒。またたく速さと、始まりがそれぞれ違う。
    Mote { size: f32, tone: Tone, phase: f32 },
    /// `from` から `at` へ走る光の尾。
    Comet { from: Point },
    /// 着いた所の、十字の光。
    Flare { size: f32 },
}

impl Kind for LightParticle {
    fn born(go: &Move, crowd: &mut Crowd<Self>, dice: &mut Dice) {
        let u = go.look.unit;
        let mut mote = |at: Point, speed: Point, wait: f32, dice: &mut Dice| {
            let size = dice.between(0.9, 2.3) * u;
            let kind = Self::Mote { size, tone: dice.pick(COLORS), phase: dice.angle() };
            crowd.add(Item::new(kind, at, dice.between(26., 52.)).moving(speed * u).after(wait));
        };
        let count = match go.pace {
            Pace::Held => 1,
            Pace::Step => 9,
            Pace::Jump => 20,
        };
        for _ in 0..count {
            let at = go.to + Point::new(dice.around(4. * u), dice.around(14. * u));
            let speed = Point::toward(dice.angle(), dice.between(0.2, 2.2)) + Point::new(0., -0.5);
            let wait = if go.pace == Pace::Jump { dice.between(5., 9.) } else { 0. };
            mote(at, speed, wait, dice);
        }
        if go.pace != Pace::Jump {
            return;
        }
        // 彗星が通った順に、こぼれて散る
        let count = (go.by().length() / (11. * u)).clamp(8., 44.) as usize;
        for n in 0..count {
            let t = (n as f32 + dice.between(0., 1.)) / count as f32;
            let scatter = Point::new(dice.around(7. * u), dice.around(7. * u));
            let speed = Point::toward(go.angle() + dice.around(1.6), dice.between(0.3, 2.4));
            mote(go.along(t) + scatter, speed, t * 8., dice);
        }
        crowd.add(Item::new(Self::Comet { from: go.from - go.to }, go.to, 20.));
        crowd.add(Item::new(Self::Flare { size: 30. * u }, go.to, 20.).after(7.));
    }

    fn step(item: &mut Item<Self>, look: &Look) {
        if let Self::Mote { phase, .. } = item.kind {
            item.slow(0.93);
            // 出たばかりは勢いで進み、遅くなるほど風に流される
            let wind = breeze(item.at * (1. / look.unit), item.age as f32 * 0.03 + phase * 0.1);
            item.at = item.at + wind * (0.55 * look.unit * item.passed());
        }
    }

    fn shapes(item: &Item<Self>, look: &Look, out: &mut Vec<Shape>) {
        let (at, t, u) = (item.at, item.passed(), look.unit);
        match &item.kind {
            Self::Mote { size, tone, phase } => {
                let twinkle = 0.62 + 0.38 * (item.age as f32 * 0.42 + phase).sin();
                let strength = shown(t, 0.08, 0.35) * twinkle;
                let color = tone.on(look.is_light);
                out.push(Shape::Mist { at, radius: size * 4.2, color: color.faded(strength * 0.55) });
                // ときどき、ひときわ強く光る
                if twinkle > 0.93 && *size > 1.5 * u {
                    let points = star(at, 4, size * 3.4, size * 0.5, 0.);
                    out.push(Shape::Fill { points, color: color.faded(strength) });
                }
                let core = if look.is_light { color } else { color.under(style::Color::WHITE.faded(0.55)) };
                out.push(Shape::Light {
                    at,
                    radius: size * (0.5 + 0.5 * strength),
                    color: core.faded(strength),
                });
            }
            Self::Comet { from } => {
                let (head, tail) = (eased(t * 2.4), eased(t * 1.25 - 0.18));
                let (head, tail) = (at + *from * (1. - head), at + *from * (1. - tail));
                let along = head - tail;
                if along.length() < 1. {
                    return;
                }
                let color = COMET.on(look.is_light).faded(item.left());
                let across = Point::toward(along.angle() + std::f32::consts::FRAC_PI_2, 1.);
                for (half, strength) in [(5.5, 0.28), (1.7, 1.)] {
                    let side = across * (half * u);
                    let points =
                        vec![tail, head + side, head + Point::toward(along.angle(), half * u), head - side];
                    let (from, to) = (color.faded(0.), color.faded(strength));
                    out.push(Shape::Shade { points, angle: along.angle(), from, to });
                }
                out.push(Shape::Mist { at: head, radius: 15. * u, color: color.faded(0.8) });
            }
            Self::Flare { size } => {
                let (open, color) = (eased(t * 2.), COMET.on(look.is_light).faded(item.left().powi(2)));
                out.push(Shape::Mist { at, radius: size * 0.9 * open, color: color.faded(0.5) });
                for (angle, length) in [(0., 1.), (std::f32::consts::FRAC_PI_4, 0.5)] {
                    let points = star(at, 4, size * open * length, size * 0.045, angle);
                    out.push(Shape::Fill { points, color: color.faded(0.85) });
                }
            }
        }
    }
}
