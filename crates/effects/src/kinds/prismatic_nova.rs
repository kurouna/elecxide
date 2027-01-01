//! 虹の結晶。面が見る角度で色を変えながら回り、ばらばらに開いて消える。跳ぶと、白い光が結晶に当たって 7 色に分かれる。

use std::f32::consts::FRAC_PI_2;
use std::sync::LazyLock;

use crate::shape::{Point, Shape, star};
use crate::tools::brief::{Crowd, Item, Kind, Look, Move, Pace};
use crate::tools::dice::Dice;
use crate::tools::motion::{Tone, between, eased, shown, spectrum, sprung};
use crate::tools::solid::Solid;
use style::Color;

const BEAM: Tone = Tone(0xffff_ffff, 0x7a86_a8ff);

type Face = [Solid; 3];

/// 正八面体と正二十面体。
static OCTAHEDRON: LazyLock<Vec<Face>> = LazyLock::new(|| {
    let corner = |n: usize| if n.is_multiple_of(2) { 1. } else { -1. };
    (0..8)
        .map(|n| {
            [
                Solid::new(corner(n), 0., 0.),
                Solid::new(0., corner(n / 2), 0.),
                Solid::new(0., 0., corner(n / 4)),
            ]
        })
        .collect()
});
static ICOSAHEDRON: LazyLock<Vec<Face>> = LazyLock::new(|| {
    // 黄金比の長方形 3 枚の角が、頂点になる
    let (a, b) = (0.525_73, 0.850_65);
    let mut corners = Vec::new();
    for (p, q) in [(a, b), (a, -b), (-a, b), (-a, -b)] {
        corners.extend([Solid::new(p, q, 0.), Solid::new(0., p, q), Solid::new(q, 0., p)]);
    }
    let is_edge = |p: Solid, q: Solid| (p + q * -1.).length() < 1.2;
    let mut faces = Vec::new();
    for (i, &p) in corners.iter().enumerate() {
        for (j, &q) in corners.iter().enumerate().skip(i + 1).filter(|(_, q)| is_edge(p, **q)) {
            let rest = corners[j + 1..].iter().filter(|r| is_edge(p, **r) && is_edge(q, **r));
            faces.extend(rest.map(|&r| [p, q, r]));
        }
    }
    faces
});

#[derive(Debug)]
pub(crate) enum PrismaticNova {
    Gem {
        is_fine: bool,
        size: f32,
        hue: f32,
        turn: Point,
        spin: Point,
    },
    /// `from` から届く白い光。
    Beam {
        from: Point,
    },
    /// 分かれた 1 色。
    Ray {
        angle: f32,
        length: f32,
        hue: f32,
    },
    Glint {
        size: f32,
        hue: f32,
    },
}

impl Kind for PrismaticNova {
    fn born(go: &Move, crowd: &mut Crowd<Self>, dice: &mut Dice) {
        let u = go.look.unit;
        let hue = dice.between(0., 360.);
        let mut gem = |is_fine, at: Point, size: f32, life, wait, dice: &mut Dice| {
            let turn = Point::new(dice.angle(), dice.angle());
            let spin = Point::new(dice.between(0.05, 0.09), dice.between(-0.1, 0.1));
            crowd
                .add(Item::new(Self::Gem { is_fine, size: size * u, hue, turn, spin }, at, life).after(wait));
        };
        match go.pace {
            Pace::Held => {}
            // 打っている文字に重ならないように、行の上で回る
            Pace::Step => gem(false, go.to - Point::new(0., 20. * u), 9., 32., 0., dice),
            Pace::Jump => gem(true, go.to, 25., 48., 4., dice),
        }
        let glints = if go.pace == Pace::Held { 1 } else { 4 };
        for n in 0..glints {
            let at = go.to + Point::toward(dice.angle(), dice.between(8., 20.) * u);
            let kind = Self::Glint { size: dice.between(4., 8.) * u, hue: hue + 80. * n as f32 };
            crowd.add(Item::new(kind, at, dice.between(12., 22.)).after(n as f32 * 3.));
        }
        if go.pace == Pace::Jump {
            crowd.add(Item::new(Self::Beam { from: go.from - go.to }, go.to, 26.));
            for n in 0..7_u8 {
                let t = f32::from(n) / 6.;
                let kind = Self::Ray {
                    // 青いほど大きく曲がる
                    angle: go.angle() + 0.16 + 0.62 * t,
                    length: dice.between(95., 130.) * u,
                    hue: 275. * t,
                };
                crowd.add(Item::new(kind, go.to, 34.).after(6.));
            }
        }
    }

    fn shapes(item: &Item<Self>, look: &Look, out: &mut Vec<Shape>) {
        let (at, t, u) = (item.at, item.passed(), look.unit);
        match &item.kind {
            Self::Gem { is_fine, size, hue, turn, spin } => {
                let faces = if *is_fine { &*ICOSAHEDRON } else { &*OCTAHEDRON };
                let turn = *turn + *spin * item.age as f32;
                let (grown, open) = (sprung(t * 3.2), between(t, 0.42, 1.).powi(2));
                let strength = 1. - between(t, 0.5, 1.);
                for face in faces {
                    let corners = face.map(|p| p.turned(turn.x, turn.y, 0.));
                    let middle = (corners[0] + corners[1] + corners[2]) * (1. / 3.);
                    // 面は外へ離れながら縮む
                    let flat = corners.map(|p| {
                        let p = middle * (1. + 1.5 * open) + (p + middle * -1.) * (1. - 0.45 * open);
                        at + p.flat() * (size * grown)
                    });
                    let normal = middle * (1. / middle.length());
                    let (facing, shine) = (-normal.z, normal.dot(Solid::new(-0.45, -0.7, -0.55)));
                    // 薄い膜のように、傾きで色が移る
                    let color = spectrum(hue + 150. * facing + 70. * normal.x, look.is_light);
                    let lit = color.under(Color::WHITE.faded(0.75 * shine.max(0.).powi(3)));
                    let faint = if facing > 0. { 0.5 } else { 0.16 };
                    out.push(Shape::Fill { points: flat.to_vec(), color: lit.faded(faint * strength) });
                    if facing > -0.2 {
                        let edge = if look.is_light { color } else { lit.under(Color::WHITE.faded(0.4)) };
                        let points = vec![flat[0], flat[1], flat[2], flat[0]];
                        let color = edge.faded(0.75 * strength * (0.4 + facing.max(0.)));
                        out.push(Shape::Stroke { points, width: 0.9 * u, color });
                    }
                }
            }
            Self::Beam { from } => {
                let (head, tail) = (eased(t * 4.), between(t, 0.35, 1.));
                let (begin, end) = (at + *from * (1. - tail), at + *from * (1. - head));
                let side = Point::toward(from.angle() + FRAC_PI_2, 1.3 * u);
                let color = BEAM.on(look.is_light).faded(item.left());
                for (times, faint) in [(4., 0.16), (1., 0.9)] {
                    let side = side * times;
                    let points = vec![begin, end + side, end - side];
                    out.push(Shape::Fill { points, color: color.faded(faint) });
                }
            }
            Self::Ray { angle, length, hue } => {
                let (head, tail) = (eased(t * 1.9), between(t, 0.3, 1.).powi(2));
                let edge = |d: f32, side: f32| at + Point::toward(angle + side * 0.052, length * d);
                let points = vec![edge(tail, -1.), edge(head, -1.), edge(head, 1.), edge(tail, 1.)];
                let color = spectrum(*hue, look.is_light).faded(0.85 * item.left());
                out.push(Shape::Shade { points, angle: *angle, from: color, to: color.faded(0.) });
            }
            Self::Glint { size, hue } => {
                let strength = shown(t, 0.3, 0.4);
                let color = spectrum(*hue, look.is_light);
                out.push(Shape::Mist { at, radius: *size, color: color.faded(0.6 * strength) });
                let points = star(at, 4, size * strength, size * 0.12, t);
                out.push(Shape::Fill { points, color: color.faded(0.95) });
            }
        }
    }
}
