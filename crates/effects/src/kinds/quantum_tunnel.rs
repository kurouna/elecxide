//! 量子のトンネル。カーソルが波になって、奥行きのある輪をくぐり抜け、着いた所で 1 点に定まる。まわりを電子が回る。

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::shape::{Point, Shape, part_of, ribbon};
use crate::tools::brief::{Crowd, Item, Kind, Look, Move, Pace};
use crate::tools::dice::Dice;
use crate::tools::motion::{Tone, between, eased, shown, sprung};
use crate::tools::solid::Solid;
use style::Color;

const CYAN: Tone = Tone(0x4df0_ffff, 0x0088_b8ff);
const MAGENTA: Tone = Tone(0xff62_d6ff, 0xc818_98ff);
const LIME: Tone = Tone(0xb8ff_6aff, 0x4c9a_00ff);
/// 波を描く点の数。
const WAVE: usize = 110;

#[derive(Debug)]
pub(crate) enum QuantumTunnel {
    /// `from` から `at` へ進む波。
    Packet { from: Point },
    /// くぐる輪。`angle` は道のりの向き。
    Gate { angle: f32, radius: f32 },
    /// カーソルを捕まえる 4 つの角。
    Lock { reach: f32 },
    /// 電子が回る軌道。
    Orbit { radius: f32, tilt: f32, turn: f32, tone: Tone },
    /// 元の所でばらばらになった、カーソルのかけら。
    Bit { size: f32, tone: Tone },
}

impl Kind for QuantumTunnel {
    fn born(go: &Move, crowd: &mut Crowd<Self>, dice: &mut Dice) {
        let u = go.look.unit;
        let (reach, life, wait, orbits, radius) = match go.pace {
            Pace::Held => (13., 12., 0., 0, 0.),
            Pace::Step => (19., 24., 0., 1, 15.),
            Pace::Jump => (54., 52., 9., 3, 30.),
        };
        crowd.add(Item::new(Self::Lock { reach: reach * u }, go.to, life).after(wait));
        let start = dice.angle();
        for n in 0..orbits {
            let turn = start + TAU / 2. * n as f32 / orbits as f32;
            let tone = [CYAN, MAGENTA, LIME][n % 3];
            let kind = Self::Orbit { radius: radius * u, tilt: 1.2, turn, tone };
            crowd.add(Item::new(kind, go.to, life + 10.).after(wait + 4.));
        }
        if go.pace != Pace::Jump {
            return;
        }
        crowd.add(Item::new(Self::Packet { from: go.from - go.to }, go.to, 22.));
        let gates = (go.by().length() / (38. * u)).clamp(2., 9.) as usize;
        for n in 0..gates {
            let t = (n as f32 + 0.5) / gates as f32;
            let kind = Self::Gate { angle: go.angle(), radius: 19. * u };
            crowd.add(Item::new(kind, go.along(t), 22.).after(t * 12.));
        }
        for n in 0..18_u8 {
            let place = Point::new(f32::from(n % 3) - 1., f32::from(n / 3) - 2.5) * (3.2 * u);
            let speed = Point::toward(go.angle() + dice.around(0.9), dice.between(0.6, 4.) * u);
            let kind = Self::Bit { size: 2.6 * u, tone: dice.pick(&[CYAN, MAGENTA]) };
            crowd.add(Item::new(kind, go.from + place, dice.between(14., 28.)).moving(speed));
        }
    }

    fn step(item: &mut Item<Self>, _: &Look) {
        if matches!(item.kind, Self::Bit { .. }) {
            item.slow(0.94);
        }
    }

    fn shapes(item: &Item<Self>, look: &Look, out: &mut Vec<Shape>) {
        let (at, t, u) = (item.at, item.passed(), look.unit);
        let on = |tone: Tone| tone.on(look.is_light);
        let hot = |color: Color| if look.is_light { color } else { color.under(Color::WHITE.faded(0.7)) };
        match &item.kind {
            Self::Packet { from } => {
                let length = from.length();
                let (along, across) = (from.angle(), from.angle() + FRAC_PI_2);
                // 波の山は行き先へ進み、進むほど広がる。着くと 1 点に縮む
                let middle = 1. - eased(t * 1.15);
                let wide =
                    (26. + 60. * between(t, 0., 0.6)) * (1. - between(t, 0.7, 1.)).max(0.05) * u / length;
                let strength = 1. - between(t, 0.8, 1.);
                let spot = |n: usize| (middle + wide * 3. * (2. * n as f32 / WAVE as f32 - 1.)).clamp(0., 1.);
                let tall = |s: f32| (-((s - middle) / wide).powi(2) * 0.7).exp();
                let base = |s: f32| at + Point::toward(along, s * length);
                let phase = |s: f32| s * length * 0.24 / u + item.age as f32 * 0.75;
                let spine: Vec<_> = (0..=WAVE).map(|n| base(spot(n))).collect();
                // 居る確からしさ
                let cloud =
                    ribbon(&spine, |n| 15. * u * tall(spot((n * WAVE as f32).round() as usize)).powi(2));
                out.push(Shape::Fill { points: cloud, color: on(CYAN).faded(0.16 * strength) });
                // 実部と虚部。2 本で 1 つの螺旋になる
                for (tone, late) in [(MAGENTA, FRAC_PI_2), (CYAN, 0.)] {
                    let lift = |n: usize| {
                        let s = spot(n);
                        base(s) + Point::toward(across, 14. * u * tall(s) * (phase(s) + late).sin())
                    };
                    let points = (0..=WAVE).map(lift).collect();
                    out.extend(Shape::glowing(points, 1.4 * u, on(tone).faded(0.95 * strength)));
                }
                out.push(Shape::Mist {
                    at: base(middle),
                    radius: 22. * u,
                    color: on(CYAN).faded(0.5 * strength),
                });
            }
            Self::Gate { angle, radius } => {
                let size = radius * (0.55 + 0.45 * sprung(t * 2.));
                let side = |n: usize| {
                    // 道のりに直交する輪を、少し斜めから見る
                    let p = Point::toward(TAU * n as f32 / 28., size);
                    at + Point::new(p.x * 0.3, p.y).turned(*angle)
                };
                let color = on(CYAN).faded(0.85 * item.left().powf(1.3));
                out.extend(Shape::glowing((0..=28).map(side).collect(), 1.2 * u, color));
            }
            Self::Lock { reach } => {
                let (near, strength) = (sprung(t * 3.), shown(t, 0.08, 0.6));
                let (wide, high) = (7.5 * u, 11.5 * u);
                let away = reach * (1. - near);
                for (x, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                    let corner = at + Point::new(x * (wide + away), y * (high + away));
                    let arm = 5. * u;
                    let points =
                        vec![corner - Point::new(x * arm, 0.), corner, corner - Point::new(0., y * arm)];
                    out.extend(Shape::glowing(points, 1.5 * u, on(CYAN).faded(strength)));
                }
                // 捕まえた瞬間に、十字が走る
                let line = between(t, 0.16, 0.5);
                if line > 0. && line < 1. && *reach > 30. * u {
                    let color = on(CYAN).faded(0.5 * (1. - line));
                    for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                        let way = Point::new(x, y) * (80. * u);
                        let points = vec![at + way * (0.25 + line * 0.5), at + way * (0.35 + line)];
                        out.push(Shape::Stroke { points, width: 1. * u, color });
                    }
                }
            }
            Self::Orbit { radius, tilt, turn, tone } => {
                let (open, strength) = (eased(t * 3.), shown(t, 0.12, 0.6));
                let place = |angle: f32| {
                    let p = Point::toward(angle, 1.);
                    at + Solid::new(p.x, p.y, 0.).turned(*tilt, 0., *turn).flat() * (radius * open)
                };
                let track: Vec<_> = (0..=36).map(|n| place(TAU * n as f32 / 36.)).collect();
                let color = on(*tone);
                out.push(Shape::Stroke { points: track, width: 0.8 * u, color: color.faded(0.3 * strength) });
                let now = item.age as f32 * 0.23 + turn * 2.;
                let tail: Vec<_> = (0..=10_u8).map(|n| place(now - f32::from(n) * 0.13)).collect();
                let tail = part_of(&tail, 0., 1.);
                if tail.len() > 2 {
                    let points = ribbon(&tail, |s| 1.5 * u * (1. - s));
                    out.push(Shape::Fill { points, color: color.faded(0.8 * strength) });
                }
                out.push(Shape::Mist { at: place(now), radius: 8. * u, color: color.faded(0.8 * strength) });
                out.push(Shape::Light { at: place(now), radius: 2. * u, color: hot(color).faded(strength) });
            }
            Self::Bit { size, tone } => {
                let color = on(*tone).faded(item.left());
                out.push(Shape::bar(at, size * item.left(), size * item.left(), 0., color));
            }
        }
    }
}
