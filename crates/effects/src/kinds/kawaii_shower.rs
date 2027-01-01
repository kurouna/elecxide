//! かわいいものの噴水。ハート、星、花びら、しゃぼん玉が弾んで舞う。跳ぶと、雲から雲へ虹が架かる。

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::shape::{Point, Shape, ellipse, ring, star};
use crate::tools::brief::{Crowd, Item, Kind, Look, Move, Pace};
use crate::tools::dice::Dice;
use crate::tools::motion::{Tone, between, breeze, eased, shown, sprung};
use crate::tools::solid::Solid;
use style::Color;

const PINKS: &[Tone] =
    &[Tone(0xff7f_b2ff, 0xf04a_8cff), Tone(0xffa3_c8ff, 0xe85a_a0ff), Tone(0xff94_94ff, 0xf050_5cff)];
const GOLDS: &[Tone] = &[Tone(0xffe2_7aff, 0xf7b2_00ff), Tone(0xffd0_8aff, 0xff99_20ff)];
const PETALS: &[Tone] = &[Tone(0xffd2_e4ff, 0xffa0_c6ff), Tone(0xffe4_f0ff, 0xffb4_d2ff)];
const BUBBLE: Tone = Tone(0xaee6_ffff, 0x3da8_e8ff);
/// 虹。外から順に。
const BOW: [Tone; 6] = [
    Tone(0xff8f_a8ff, 0xff7a_98ff),
    Tone(0xffbe_86ff, 0xffa8_60ff),
    Tone(0xfff0_94ff, 0xf7d0_30ff),
    Tone(0xa8f0_b0ff, 0x6ad8_80ff),
    Tone(0x9ad8_ffff, 0x60b8_f8ff),
    Tone(0xd2b4_ffff, 0xb08c_f4ff),
];
const CLOUD: Tone = Tone(0xffff_ffff, 0xffff_ffff);
const INK: Tone = Tone(0x7a2f_54ff, 0x7a2f_54ff);

#[derive(Debug)]
pub(crate) enum KawaiiShower {
    Heart {
        size: f32,
        lean: f32,
        tone: Tone,
        has_face: bool,
    },
    Star {
        size: f32,
        spin: f32,
        tone: Tone,
    },
    /// ひらひらと裏返りながら落ちる。
    Petal {
        size: f32,
        turn: Point,
        tone: Tone,
    },
    /// 終わりに割れる。
    Bubble {
        size: f32,
        phase: f32,
    },
    /// `from` から `at` へ架かる。
    Bow {
        from: Point,
        height: f32,
    },
    Cloud {
        size: f32,
    },
}

/// ハートの輪郭。下のとがりが `(0, 1)`。
fn heart(t: f32) -> Point {
    let (sin, cos) = (TAU * t).sin_cos();
    let y = 13. * cos - 5. * (2. * TAU * t).cos() - 2. * (3. * TAU * t).cos() - (4. * TAU * t).cos();
    Point::new(16. * sin.powi(3), -y) * (1. / 17.)
}

impl KawaiiShower {
    /// ばらまくもの 1 つ。
    fn candy(u: f32, dice: &mut Dice) -> Self {
        match dice.between(0., 10.) {
            n if n < 4. => {
                let (size, lean) = (dice.between(4., 7.) * u, dice.around(0.9));
                Self::Heart { size, lean, tone: dice.pick(PINKS), has_face: false }
            }
            n if n < 6.5 => {
                let (size, spin) = (dice.between(4., 6.5) * u, dice.around(0.16));
                Self::Star { size, spin, tone: dice.pick(GOLDS) }
            }
            n if n < 8.5 => {
                let turn = Point::new(dice.angle(), dice.angle());
                Self::Petal { size: dice.between(4., 6.) * u, turn, tone: dice.pick(PETALS) }
            }
            _ => Self::Bubble { size: dice.between(3.5, 7.) * u, phase: dice.angle() },
        }
    }
}

impl Kind for KawaiiShower {
    fn born(go: &Move, crowd: &mut Crowd<Self>, dice: &mut Dice) {
        let u = go.look.unit;
        let (count, force, wait) = match go.pace {
            Pace::Held => (1, 1.9, 0.),
            Pace::Step => (4, 2.5, 0.),
            Pace::Jump => (20, 4.6, 16.),
        };
        for _ in 0..count {
            let speed = Point::toward(-FRAC_PI_2 + dice.around(1.9), dice.between(0.55, 1.) * force * u);
            let at = go.to + Point::new(dice.around(6. * u), -6. * u);
            let life = if go.pace == Pace::Held { 26. } else { dice.between(38., 62.) };
            crowd.add(
                Item::new(Self::candy(u, dice), at, life).moving(speed).after(wait + dice.between(0., 6.)),
            );
        }
        if go.pace != Pace::Jump {
            return;
        }
        let from = go.from - go.to;
        // 文字ではなく、行の下に雲を置く
        let below = Point::new(0., 15. * u);
        let height = (from.length() * 0.32).clamp(30. * u, 110. * u);
        crowd.add(Item::new(Self::Bow { from, height }, go.to, 62.));
        crowd.add(Item::new(Self::Cloud { size: 8. * u }, go.from + below, 42.));
        crowd.add(Item::new(Self::Cloud { size: 9. * u }, go.to + below, 36.).after(17.));
        let tone = PINKS[0];
        let big = Self::Heart { size: 15. * u, lean: 0., tone, has_face: true };
        let speed = Point::new(0., -0.75 * u);
        crowd.add(Item::new(big, go.to - Point::new(0., 24. * u), 48.).moving(speed).after(18.));
    }

    fn step(item: &mut Item<Self>, look: &Look) {
        let u = look.unit;
        let wind = breeze(item.at * (1. / u), item.age as f32 * 0.04);
        match &item.kind {
            Self::Heart { has_face: true, .. } => item.slow(0.96),
            Self::Heart { .. } | Self::Star { .. } => {
                item.speed = item.speed * 0.985 + Point::new(0., 0.1 * u);
            }
            Self::Petal { .. } => {
                item.speed = item.speed * 0.95 + Point::new(wind.x * 0.05, 0.045) * u;
            }
            Self::Bubble { .. } => item.speed = item.speed * 0.95 + Point::new(wind.x * 0.04, -0.03) * u,
            Self::Bow { .. } | Self::Cloud { .. } => {}
        }
    }

    fn shapes(item: &Item<Self>, look: &Look, out: &mut Vec<Shape>) {
        let (at, t, u) = (item.at, item.passed(), look.unit);
        let on = |tone: Tone| tone.on(look.is_light);
        let (grown, strength) = (sprung(t * 5.), 1. - between(t, 0.7, 1.));
        let white = Color::WHITE.faded(0.8 * strength);
        match &item.kind {
            Self::Heart { size, lean, tone, has_face } => {
                // とくん、とくん
                let beat = 1. + 0.09 * (item.age as f32 * 0.42).sin();
                let size = Point::new(size * grown * beat, size * grown * (2. - beat));
                let place = |p: Point| at + Point::new(p.x * size.x, p.y * size.y).turned(*lean);
                let points: Vec<_> = (0..30_u8).map(|n| place(heart(f32::from(n) / 30.))).collect();
                let color = on(*tone).faded(strength);
                let pale = on(*tone).under(Color::WHITE.faded(0.45)).faded(strength);
                out.push(Shape::Shade { points, angle: FRAC_PI_2, from: pale, to: color });
                let shine = ellipse(place(Point::new(-0.42, -0.42)), size.x * 0.16, size.y * 0.11);
                out.push(Shape::Fill { points: shine, color: white });
                if *has_face {
                    let ink = on(INK).faded(strength);
                    for x in [-0.3, 0.3] {
                        let eye = ellipse(place(Point::new(x, -0.1)), size.x * 0.07, size.y * 0.1);
                        out.push(Shape::Fill { points: eye, color: ink });
                        let cheek = ellipse(place(Point::new(x * 1.7, 0.08)), size.x * 0.1, size.y * 0.06);
                        out.push(Shape::Fill { points: cheek, color: white.faded(0.5) });
                    }
                    let smile = |n: u8| {
                        let p = Point::toward(PI * (0.15 + 0.7 * f32::from(n) / 8.), 0.16);
                        place(p)
                    };
                    out.push(Shape::Stroke {
                        points: (0..=8).map(smile).collect(),
                        width: 1.3 * u,
                        color: ink,
                    });
                }
            }
            Self::Star { size, spin, tone } => {
                let (size, angle) = (size * grown, spin * item.age as f32 - FRAC_PI_2);
                let color = on(*tone).faded(strength);
                let points = star(at, 5, size, size * 0.52, angle);
                let pale = on(*tone).under(Color::WHITE.faded(0.5)).faded(strength);
                let mut edge = points.clone();
                edge.push(points[0]);
                out.push(Shape::Shade { points, angle: FRAC_PI_2, from: pale, to: color });
                // 太い線で、角を丸く見せる
                out.push(Shape::Stroke { points: edge, width: 1.5 * u, color });
            }
            Self::Petal { size, turn, tone } => {
                let (age, size) = (item.age as f32, size * grown);
                let side = |n: u8| {
                    let (sin, cos) = (TAU * f32::from(n) / 18.).sin_cos();
                    // 片方がとがり、反対に切れ込みがある
                    let dent = if n == 0 { 0.72 } else { 1. };
                    let p = Solid::new(cos * dent, sin * 0.55 * (1. + 0.35 * cos), 0.);
                    at + p.turned(turn.x + age * 0.09, turn.y + age * 0.06, turn.x + age * 0.02).flat() * size
                };
                let points = (0..18).map(side).collect();
                out.push(Shape::Fill { points, color: on(*tone).faded(0.95 * strength) });
            }
            Self::Bubble { size, phase } => {
                let color = on(BUBBLE);
                let burst = between(t, 0.86, 1.);
                let size = size * grown;
                if burst > 0. {
                    for n in 0..6_u8 {
                        let way = TAU * f32::from(n) / 6. + phase;
                        let points =
                            [1., 1.45].map(|far| at + Point::toward(way, size * far * (0.8 + 0.6 * burst)));
                        let color = color.faded(1. - burst);
                        out.push(Shape::Stroke { points: points.to_vec(), width: 1.1 * u, color });
                    }
                    return;
                }
                let wobble = 0.07 * (item.age as f32 * 0.3 + phase).sin();
                let (rx, ry) = (size * (1. + wobble), size * (1. - wobble));
                let mut edge = ellipse(at, rx, ry);
                out.push(Shape::Fill { points: edge.clone(), color: color.faded(0.18) });
                edge.push(edge[0]);
                out.push(Shape::Stroke { points: edge, width: 1. * u, color: color.faded(0.9) });
                let shine = ellipse(at - Point::new(rx, ry) * 0.38, size * 0.2, size * 0.14);
                out.push(Shape::Fill { points: shine, color: Color::WHITE.faded(0.9) });
            }
            Self::Bow { from, height } => {
                let (head, tail) = (eased(t * 2.2), eased(between(t, 0.5, 1.)));
                let strength = 1. - between(t, 0.75, 1.);
                for (n, tone) in BOW.iter().enumerate() {
                    let tall = height - n as f32 * 3. * u;
                    let side = |n: u8| {
                        let s = tail + (head - tail) * f32::from(n) / 32.;
                        at + *from * (1. - s) + Point::new(0., 11. * u - tall * (PI * s).sin())
                    };
                    let points = (0..=32).map(side).collect();
                    out.push(Shape::Stroke {
                        points,
                        width: 3.1 * u,
                        color: on(*tone).faded(0.82 * strength),
                    });
                }
            }
            Self::Cloud { size } => {
                let strength = shown(t, 0.1, 0.65);
                let color = on(CLOUD).faded(0.95 * strength);
                let puffs = [
                    (-1.25, 0.15, 0.72),
                    (1.25, 0.18, 0.68),
                    (-0.45, -0.3, 0.9),
                    (0.55, -0.22, 0.82),
                    (0., 0.3, 0.85),
                ];
                if look.is_light {
                    // 白い地でも形が分かるように、うすい縁を付ける
                    for (x, y, r) in puffs {
                        let points = ring(at + Point::new(x, y) * (size * grown), size * r * grown);
                        out.push(Shape::Stroke {
                            points,
                            width: 2. * u,
                            color: on(BUBBLE).faded(0.5 * strength),
                        });
                    }
                }
                for (x, y, r) in puffs {
                    let points =
                        ellipse(at + Point::new(x, y) * (size * grown), size * r * grown, size * r * grown);
                    out.push(Shape::Fill { points, color });
                }
            }
        }
    }
}
