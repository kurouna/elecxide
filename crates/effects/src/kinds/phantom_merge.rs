//! 幻影。カーソルの分身が弧を描いて飛び、螺旋の尾を引く霊が吸い込まれて、1 つに重なる。

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::shape::{Point, Shape, ribbon, ring, star};
use crate::tools::brief::{Crowd, Item, Kind, Look, Move, Pace};
use crate::tools::dice::Dice;
use crate::tools::motion::{Tone, between, eased, shown};

const COLORS: [Tone; 3] =
    [Tone(0x5cf2_ffff, 0x0090_b0ff), Tone(0xff5c_a8ff, 0xd01c_70ff), Tone(0xc9b8_ffff, 0x6c4f_d0ff)];
const PALE: Tone = Tone(0xf2f6_ffff, 0x5a4f_a8ff);
/// カーソルの高さの半分。
const HEIGHT: f32 = 9.;
/// 尾を割る数。
const TAIL: usize = 14;

#[derive(Debug)]
pub(crate) enum PhantomMerge {
    /// 渦を描いて `at` に吸い込まれる霊。
    Spirit { angle: f32, radius: f32, turns: f32, tone: Tone },
    /// `from` から `at` へ飛ぶ、カーソルの分身。`bend` は、横へふくらむ大きさ。
    Double { from: Point, bend: f32, tone: Tone },
    /// 重なった瞬間の光。
    Merge { size: f32 },
}

/// 渦の上の、`t` のときの所。初めはゆっくり、近づくほど速い。
fn swirl(angle: f32, radius: f32, turns: f32, t: f32) -> Point {
    let t = t.clamp(0., 1.).powf(1.7);
    Point::toward(angle + TAU * turns * t, radius * (1. - t).powf(0.8))
}

impl Kind for PhantomMerge {
    fn born(go: &Move, crowd: &mut Crowd<Self>, dice: &mut Dice) {
        let u = go.look.unit;
        let (spirits, radius, turns, life) = match go.pace {
            Pace::Held => (0, 0., 0., 0.),
            Pace::Step => (2, 26., 0.55, 22.),
            Pace::Jump => (6, 64., 0.8, 34.),
        };
        let (start, way) = (dice.angle(), dice.pick(&[1., -1.]));
        for n in 0..spirits {
            let angle = start + TAU * n as f32 / spirits as f32;
            let radius = radius * dice.between(0.85, 1.15) * u;
            let kind = Self::Spirit { angle, radius, turns: turns * way, tone: COLORS[n % 3] };
            crowd.add(Item::new(kind, go.to, life).after(dice.between(0., 3.)));
        }
        let from = go.from - go.to;
        match go.pace {
            Pace::Held | Pace::Step => {
                let reach = if go.pace == Pace::Held { 16. } else { 26. };
                for (n, side) in [-1., 1.].into_iter().enumerate() {
                    let from = Point::new(side * reach * u, 0.);
                    crowd.add(Item::new(Self::Double { from, bend: 0., tone: COLORS[n] }, go.to, 10.));
                }
            }
            Pace::Jump => {
                for (n, bend) in [-0.34, -0.17, 0., 0.17, 0.34].into_iter().enumerate() {
                    let bend = bend * from.length().min(420. * u);
                    let kind = Self::Double { from, bend, tone: COLORS[n % 3] };
                    crowd.add(Item::new(kind, go.to, 30.).after(bend.abs() / from.length() * 10.));
                }
                crowd.add(Item::new(Self::Merge { size: 30. * u }, go.to, 18.).after(31.));
                return;
            }
        }
        crowd.add(Item::new(Self::Merge { size: 9. * u }, go.to, 10.).after(8.));
    }

    fn shapes(item: &Item<Self>, look: &Look, out: &mut Vec<Shape>) {
        let (at, t, u) = (item.at, item.passed(), look.unit);
        match &item.kind {
            Self::Spirit { angle, radius, turns, tone } => {
                let color = tone.on(look.is_light).faded(shown(t, 0.25, 0.9));
                let head = at + swirl(*angle, *radius, *turns, t);
                let spine: Vec<_> = (0..=TAIL)
                    .map(|n| at + swirl(*angle, *radius, *turns, t - 0.3 * n as f32 / TAIL as f32))
                    .collect();
                // 始めの方は尾がまだ伸びていない
                let long = (spine[0] - spine[TAIL]).length();
                if long > 1. {
                    for (half, faint) in [(4.2, 0.2), (1.9, 0.62)] {
                        let points = ribbon(&spine, |s| half * u * (1. - s).powf(0.8));
                        out.push(Shape::Fill { points, color: color.faded(faint) });
                    }
                }
                out.push(Shape::Mist { at: head, radius: 9. * u, color: color.faded(0.75) });
                let pale = PALE.on(look.is_light).faded(shown(t, 0.25, 0.9));
                out.push(Shape::Light { at: head, radius: 2.2 * u, color: pale });
            }
            Self::Double { from, bend, tone } => {
                let side = Point::toward(from.angle() + FRAC_PI_2, 1.) * *bend;
                let path = |t: f32| {
                    let t = eased(t);
                    at + *from * (1. - t) + side * (4. * t * (1. - t))
                };
                // 通った跡に、カーソルの高さの薄絹を引く
                let (color, strength) = (tone.on(look.is_light), shown(t, 0.12, 0.7));
                let edge = |side: f32| {
                    let edge = move |n: usize| {
                        let s = n as f32 / TAIL as f32;
                        path(t - 0.34 * s) + Point::new(0., side * HEIGHT * u * (1. - s * s))
                    };
                    (0..=TAIL).map(edge)
                };
                let points: Vec<_> = edge(-1.).chain(edge(1.).rev()).collect();
                let way = path(t) - path(t - 0.34);
                if way.length() > 1. {
                    let (clear, full) = (color.faded(0.), color.faded(0.5 * strength));
                    out.push(Shape::Shade { points, angle: way.angle(), from: clear, to: full });
                }
                out.push(Shape::bar(path(t), 2. * u, 2. * HEIGHT * u, 0., color.faded(0.9 * strength)));
            }
            Self::Merge { size } => {
                let (open, strength) = (eased(t), item.left().powi(2));
                let pale = PALE.on(look.is_light).faded(strength);
                out.push(Shape::Mist { at, radius: size * (0.5 + 0.5 * open), color: pale.faded(0.55) });
                // 色の版が少しずれた輪
                for (n, tone) in COLORS.iter().enumerate() {
                    let off = Point::toward(TAU * n as f32 / 3., 1.6 * u * between(t, 0., 0.5));
                    let points = ring(at + off, size * open);
                    out.push(Shape::Stroke {
                        points,
                        width: 1.1 * u,
                        color: tone.on(look.is_light).faded(strength * 0.8),
                    });
                }
                let points = star(at, 4, size * 1.25 * (1. - t * 0.4), 1.1 * u, FRAC_PI_2);
                out.push(Shape::Fill { points, color: pale });
            }
        }
    }
}
