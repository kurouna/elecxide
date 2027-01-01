//! 魔法陣。見えないペンが陣を描き上げ、傾きながら起き上がり、光って昇る。打つと、文字の上にルーンが 1 つ書かれる。

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::shape::{Point, Shape, part_of};
use crate::tools::brief::{Crowd, Item, Kind, Look, Move, Pace};
use crate::tools::dice::Dice;
use crate::tools::motion::{Tone, between, breeze, eased, shown};
use crate::tools::solid::Solid;
use style::Color;

const GOLD: Tone = Tone(0xffd8_6bff, 0xb877_00ff);
const TEAL: Tone = Tone(0x5cf5_d0ff, 0x0090_78ff);
const VIOLET: Tone = Tone(0xc79b_ffff, 0x7b3f_d6ff);
const TONES: [Tone; 3] = [GOLD, TEAL, VIOLET];

/// 創作のルーン。1 画ずつ、縦横 -1 から 1 の升に書く。
const RUNES: &[&[&[(f32, f32)]]] = &[
    &[&[(-0.5, 1.), (-0.5, -1.), (0.6, -0.3), (-0.5, 0.2)]],
    &[&[(0., 1.), (0., -1.)], &[(-0.7, -0.3), (0., -1.), (0.7, -0.3)]],
    &[&[(-0.6, 1.), (-0.6, -1.), (0.6, 1.), (0.6, -1.)]],
    &[&[(0.5, -1.), (-0.5, 0.), (0.5, 1.)], &[(-0.5, 0.), (0.7, 0.)]],
    &[&[(-0.6, -1.), (0.6, 0.), (-0.6, 1.)], &[(0.6, -1.), (0.6, 1.)]],
    &[&[(0., -1.), (0.7, 0.), (0., 1.), (-0.7, 0.), (0., -1.)], &[(0., -0.4), (0., 0.4)]],
    &[&[(-0.7, -0.8), (0.7, -0.8), (-0.7, 0.9), (0.7, 0.9)]],
    &[&[(0., 1.), (0., -0.2), (-0.7, -1.)], &[(0., -0.2), (0.7, -1.)]],
];

#[derive(Debug)]
pub(crate) enum ArcaneSigil {
    /// `is_leaving` は、飛び立った所の小さな陣。描かれず、閉じるだけ。
    Circle {
        radius: f32,
        spin: f32,
        runes: usize,
        is_leaving: bool,
    },
    Rune {
        which: usize,
        size: f32,
        tone: Tone,
    },
    Mote {
        size: f32,
        tone: Tone,
        phase: f32,
    },
}

/// 陣の置き方。真ん中と大きさに、傾きと回りを合わせる。
struct Plane {
    at: Point,
    radius: f32,
    tilt: f32,
}

impl Plane {
    /// 陣の上の点。`angle` は陣の中の向き、`far` は半径の何倍か。
    fn place(&self, angle: f32, far: f32) -> Point {
        let flat = Point::toward(angle, far);
        self.at + Solid::new(flat.x, flat.y, 0.).turned(self.tilt, 0., 0.).flat() * self.radius
    }

    fn arc(&self, far: f32, from: f32, sweep: f32) -> Vec<Point> {
        const SIDES: usize = 40;
        (0..=SIDES).map(|n| self.place(from + sweep * n as f32 / SIDES as f32, far)).collect()
    }
}

fn circle(
    plane: &Plane,
    turn: f32,
    runes: usize,
    drawn: f32,
    color: [Color; 2],
    u: f32,
    out: &mut Vec<Shape>,
) {
    let [main, inner] = color;
    let sweep = TAU * drawn;
    out.extend(Shape::glowing(plane.arc(1., turn, sweep), 1.5 * u, main));
    for (far, from, width, color) in
        [(0.93, -turn, 0.8, main), (0.66, turn, 0.9, inner), (0.3, -turn, 0.8, inner)]
    {
        out.push(Shape::Stroke { points: plane.arc(far, from, -sweep), width: width * u, color });
    }
    // 七芒星は一筆で書ける
    let tips: Vec<_> = (0..=7).map(|n| plane.place(turn + TAU * 3. * n as f32 / 7., 0.66)).collect();
    let star = part_of(&tips, 0., drawn);
    if star.len() > 1 {
        out.extend(Shape::glowing(star, 1. * u, inner));
    }
    for n in 0..runes {
        let t = n as f32 / runes as f32;
        if t >= drawn {
            continue;
        }
        let (angle, size) = (-turn + TAU * t, 0.085);
        for stroke in RUNES[n % RUNES.len()] {
            let put = |&(x, y): &(f32, f32)| {
                // 上を外に向ける
                let far = 0.795 - y * size;
                plane.place(angle + x * size / far, far)
            };
            out.push(Shape::Stroke { points: stroke.iter().map(put).collect(), width: 1. * u, color: main });
        }
    }
}

impl Kind for ArcaneSigil {
    fn born(go: &Move, crowd: &mut Crowd<Self>, dice: &mut Dice) {
        let u = go.look.unit;
        let motes = match go.pace {
            // 押しっぱなしでは、何文字かに 1 度だけ書く
            Pace::Held if dice.between(0., 1.) > 0.3 => return,
            Pace::Held => 2,
            Pace::Step => 4,
            Pace::Jump => 16,
        };
        let is_jump = go.pace == Pace::Jump;
        for _ in 0..motes {
            let wide = if is_jump { 74. } else { 16. };
            let at = go.to + Point::new(dice.around(wide * u), dice.between(0., 10.) * u);
            let tone = dice.pick(&TONES);
            let kind = Self::Mote { size: dice.between(0.9, 2.1) * u, tone, phase: dice.angle() };
            let wait = if is_jump { dice.between(6., 34.) } else { dice.between(0., 8.) };
            let speed = Point::new(0., -dice.between(0.3, 1.1) * u);
            crowd.add(Item::new(kind, at, dice.between(24., 44.)).moving(speed).after(wait));
        }
        let which = dice.between(0., RUNES.len() as f32) as usize;
        let rune = |size: f32| Self::Rune { which, size: size * u, tone: TONES[which % TONES.len()] };
        match go.pace {
            // 打っている文字の前ではなく、行の上に書く
            Pace::Held => crowd.add(Item::new(rune(4.), go.to - Point::new(0., 15. * u), 18.)),
            Pace::Step => {
                let speed = Point::new(0., -0.16 * u);
                crowd.add(Item::new(rune(6.5), go.to - Point::new(0., 18. * u), 40.).moving(speed));
            }
            Pace::Jump => {
                let spin = dice.pick(&[0.02, -0.02]);
                let arrival = Self::Circle { radius: 54. * u, spin, runes: 14, is_leaving: false };
                crowd.add(Item::new(arrival, go.to, 74.));
                let leaving = Self::Circle { radius: 22. * u, spin: -3. * spin, runes: 0, is_leaving: true };
                crowd.add(Item::new(leaving, go.from, 22.));
            }
        }
    }

    fn step(item: &mut Item<Self>, look: &Look) {
        if let Self::Mote { phase, .. } = item.kind {
            let wind = breeze(item.at * (1. / look.unit), item.age as f32 * 0.03 + phase);
            item.at = item.at + Point::new(wind.x * 0.35 * look.unit, 0.);
        }
    }

    fn shapes(item: &Item<Self>, look: &Look, out: &mut Vec<Shape>) {
        let (at, t, u) = (item.at, item.passed(), look.unit);
        let on = |tone: Tone| tone.on(look.is_light);
        match &item.kind {
            Self::Circle { radius, spin, runes, is_leaving } => {
                let turn = spin * item.age as f32 - FRAC_PI_2;
                if *is_leaving {
                    let plane = Plane { at, radius: radius * (1. - eased(t)).max(0.02), tilt: 1.1 };
                    let strength = item.left();
                    let colors = [on(VIOLET).faded(strength), on(TEAL).faded(strength)];
                    return circle(&plane, turn, *runes, 1., colors, u, out);
                }
                // 描き上げるまでは寝ていて、起き上がりながら光る
                let (drawn, rising) = (eased(t * 2.6), eased(between(t, 0.2, 0.7)));
                let strength = 1. - between(t, 0.62, 1.);
                let flash = (1. - (between(t, 0.3, 0.62) * 2. - 1.).abs()).max(0.);
                let plane = Plane {
                    at,
                    radius: radius * (0.8 + 0.2 * drawn + 0.12 * (1. - strength)),
                    tilt: 1.25 - 0.85 * rising,
                };
                out.push(Shape::Mist { at, radius: *radius, color: on(GOLD).faded(0.32 * flash) });
                let colors = [on(GOLD), on(VIOLET)].map(|c| c.faded(strength * (0.72 + 0.28 * flash)));
                circle(&plane, turn, *runes, drawn, colors, u, out);
            }
            Self::Rune { which, size, tone } => {
                let (drawn, color) = (eased(t * 2.4), on(*tone).faded(1. - between(t, 0.55, 1.)));
                out.push(Shape::Mist { at, radius: size * 1.9, color: color.faded(0.3) });
                for stroke in RUNES[*which] {
                    let points: Vec<_> = stroke.iter().map(|&(x, y)| at + Point::new(x, y) * *size).collect();
                    let points = part_of(&points, 0., drawn);
                    if points.len() > 1 {
                        out.extend(Shape::glowing(points, 1.3 * u, color));
                    }
                }
            }
            Self::Mote { size, tone, .. } => {
                let color = on(*tone).faded(shown(t, 0.2, 0.4));
                out.push(Shape::Mist { at, radius: size * 4., color: color.faded(0.6) });
                out.push(Shape::Light { at, radius: *size, color });
            }
        }
    }
}
