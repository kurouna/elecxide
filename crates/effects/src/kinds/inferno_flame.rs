//! 炎。舌のように揺れる火が立ち、火の粉が熱に乗って昇りながら冷めていく。跳ぶと、通った跡が順に燃え上がる。

use crate::shape::{Point, Shape};
use crate::tools::brief::{Crowd, Item, Kind, Look, Move, Pace};
use crate::tools::dice::Dice;
use crate::tools::motion::{between, breeze, burning, eased, shown};

/// 炎の根もとから先までを、いくつに割るか。
const LEVELS: usize = 9;

#[derive(Debug)]
pub(crate) enum InfernoFlame {
    /// 根もとは `at`。
    Tongue {
        width: f32,
        height: f32,
        phase: f32,
    },
    Ember {
        size: f32,
        phase: f32,
    },
    /// 熱で明るくなった所。
    Heat {
        radius: f32,
    },
}

/// 炎の輪郭。根もとは丸く、先へ行くほど細く、大きく揺れる。
fn tongue(root: Point, width: f32, height: f32, time: f32) -> Vec<Point> {
    let level = |n: usize| {
        let s = n as f32 / LEVELS as f32;
        let sway = (time * 0.31 + s * 3.4).sin() * 0.55 + (time * 0.53 - s * 5.2).sin() * 0.3;
        let middle = root + Point::new(sway * s * s * width * 1.5, -height * s);
        let half = width
            * (1. - s).powf(0.85)
            * (0.62 + 1.25 * s * (1. - s) + 0.1 * (time * 0.7 + s * 9.).sin() * s);
        (middle, half)
    };
    let side = |n: usize, to: f32| {
        let (middle, half) = level(n);
        middle + Point::new(half * to, 0.)
    };
    let left = (0..=LEVELS).map(|n| side(n, -1.));
    let right = (0..LEVELS).rev().map(|n| side(n, 1.));
    // 根もとの丸み
    let foot = [(0.55, 0.22), (0., 0.3), (-0.55, 0.22)];
    let foot = foot.map(|(x, y)| root + Point::new(x, y) * width);
    left.chain(right).chain(foot).collect()
}

impl Kind for InfernoFlame {
    fn born(go: &Move, crowd: &mut Crowd<Self>, dice: &mut Dice) {
        let u = go.look.unit;
        let foot = Point::new(0., 8. * u);
        let mut flame = |at: Point, size: f32, life: f32, wait: f32, dice: &mut Dice| {
            let (width, height) = (dice.between(4.5, 6.5) * size * u, dice.between(20., 30.) * size * u);
            let kind = Self::Tongue { width, height, phase: dice.between(0., 90.) };
            crowd.add(Item::new(kind, at + foot, life).after(wait));
        };
        let (embers, wait) = match go.pace {
            Pace::Held => {
                flame(go.from, 0.7, 13., 0., dice);
                (1, 0.)
            }
            Pace::Step => {
                flame(go.from, 0.85, 28., 0., dice);
                flame(go.along(0.5), 0.7, 24., 2., dice);
                (5, 0.)
            }
            Pace::Jump => {
                let count = (go.by().length() / (7. * u)).clamp(8., 40.) as usize;
                for n in 0..count {
                    let t = n as f32 / count as f32;
                    let at = go.along(t) + Point::new(dice.around(6. * u), dice.around(5. * u));
                    // 大きさをばらけさせ、ろうそくの列に見えないようにする
                    let size = 0.5 + 0.95 * dice.between(0., 1.).powi(2);
                    flame(at, size, dice.between(24., 40.), t * 12., dice);
                }
                for (x, size) in [(-9., 1.1), (9., 1.1), (0., 1.9)] {
                    flame(go.to + Point::new(x * u, 0.), size, 42., 11., dice);
                }
                (22, 11.)
            }
        };
        let is_jump = go.pace == Pace::Jump;
        for _ in 0..embers {
            let at = go.to + Point::new(dice.around(12. * u), dice.between(-4., 8.) * u);
            let speed = Point::new(dice.around(3.), -dice.between(0.6, if is_jump { 4.2 } else { 2.4 })) * u;
            let kind = Self::Ember { size: dice.between(0.8, 1.9) * u, phase: dice.angle() };
            let wait = wait + dice.between(0., 6.);
            let life = dice.between(26., 56.) * if go.pace == Pace::Held { 0.5 } else { 1. };
            crowd.add(Item::new(kind, at, life).moving(speed).after(wait));
        }
        if is_jump {
            crowd.add(Item::new(Self::Heat { radius: 44. * u }, go.to, 40.).after(8.));
            crowd.add(Item::new(Self::Heat { radius: 26. * u }, go.from, 26.));
        }
    }

    fn step(item: &mut Item<Self>, look: &Look) {
        if let Self::Ember { phase, .. } = item.kind {
            item.slow(0.95);
            let wind = breeze(item.at * (1.6 / look.unit), item.age as f32 * 0.05 + phase);
            // 熱いうちは浮く
            item.speed = item.speed + (wind * 0.1 + Point::new(0., -0.045 * item.left())) * look.unit;
        }
    }

    fn shapes(item: &Item<Self>, look: &Look, out: &mut Vec<Shape>) {
        let (at, t, u) = (item.at, item.passed(), look.unit);
        let color = |heat: f32, faint: f32| burning(heat, look.is_light).faded(faint);
        match &item.kind {
            Self::Tongue { width, height, phase } => {
                let time = item.age as f32 + phase;
                let strength = shown(t, 0.05, 0.55);
                let height = height * eased(t * 4.) * (1. - 0.75 * between(t, 0.45, 1.));
                let width = width * (1. - 0.5 * between(t, 0.4, 1.));
                let glow = at - Point::new(0., height * 0.35);
                out.push(Shape::Mist { at: glow, radius: height * 0.75, color: color(0.45, 0.3 * strength) });
                // 外は赤く、芯ほど熱い。上へ行くほど冷めて透ける
                for (size, low, high, faint) in
                    [(1., 0.42, 0.18, 0.62), (0.66, 0.68, 0.4, 0.8), (0.36, 1., 0.72, 0.92)]
                {
                    let points = tongue(at, width * size, height * size.powf(0.72), time + size * 11.);
                    out.push(Shape::Shade {
                        points,
                        angle: -std::f32::consts::FRAC_PI_2,
                        from: color(low, faint * strength),
                        to: color(high, faint * strength * 0.25),
                    });
                }
            }
            Self::Ember { size, .. } => {
                let flicker = 0.75 + 0.25 * (item.age as f32 * 0.9 + size * 9.).sin();
                let (heat, strength) = (item.left().powf(0.7), (item.left() * 2.).min(1.) * flicker);
                out.push(Shape::Mist { at, radius: size * 4.5, color: color(heat * 0.7, 0.5 * strength) });
                let back = item.speed * -1.6;
                if back.length() > 1.5 * u {
                    out.push(Shape::Stroke {
                        points: vec![at, at + back],
                        width: *size,
                        color: color(heat, 0.6 * strength),
                    });
                }
                out.push(Shape::Light {
                    at,
                    radius: size * (0.5 + 0.5 * item.left()),
                    color: color(heat, strength),
                });
            }
            Self::Heat { radius } => {
                let strength = 0.34 * shown(t, 0.15, 0.3);
                out.push(Shape::Mist { at, radius: radius * eased(t * 3.), color: color(0.42, strength) });
            }
        }
    }
}
