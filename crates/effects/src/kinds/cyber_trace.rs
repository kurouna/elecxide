//! 電気の跡。着いた所から基板の配線が伸び、信号が走る。跳ぶと、枝分かれした稲妻が 3 度打つ。

use std::f32::consts::{FRAC_PI_4, TAU};

use crate::shape::{Point, Shape, part_of, ring};
use crate::tools::brief::{Crowd, Item, Kind, Look, Move, Pace};
use crate::tools::dice::Dice;
use crate::tools::motion::{Tone, between, eased};
use style::Color;

const CYAN: Tone = Tone(0x2fe6_ffff, 0x0092_c4ff);
const COLORS: &[Tone] = &[CYAN, Tone(0x4b8d_ffff, 0x1d5f_e0ff), Tone(0x9a7b_ffff, 0x6a3f_e0ff)];

/// 稲妻が打つ時。だんだん弱くなる。
const STRIKES: [f32; 3] = [0., 6., 12.];

#[derive(Debug)]
pub(crate) enum CyberTrace {
    /// 配線。45 度ずつ曲がり、先に丸い穴がある。点は `at` からの差。
    Wire { line: Vec<Point>, tone: Tone },
    /// 稲妻の 1 本。点は `at` からの差。
    Bolt { line: Vec<Point>, width: f32 },
    /// 八角形に広がる波。
    Wave { reach: f32 },
}

/// 曲がりながら伸びる配線。
fn wire(from: Point, heading: f32, turns: usize, length: f32, dice: &mut Dice) -> Vec<Point> {
    let (mut at, mut heading) = (from, (heading / FRAC_PI_4).round() * FRAC_PI_4);
    let mut line = vec![at];
    for _ in 0..turns {
        at = at + Point::toward(heading, length * dice.between(0.55, 1.45));
        line.push(at);
        heading += dice.pick(&[FRAC_PI_4, -FRAC_PI_4]);
    }
    line
}

/// 2 点の間を、真ん中をずらしながら半分に割っていく。本物の稲妻と同じく、どの細かさでもぎざぎざになる。
/// `longest` より長くても、それより大きくはそれない。
fn jagged(from: Point, to: Point, longest: f32, dice: &mut Dice) -> Vec<Point> {
    let mut line = vec![from, to];
    for _ in 0..5 {
        let mut finer = vec![line[0]];
        for ends in line.windows(2) {
            let along = ends[1] - ends[0];
            let long = along.length();
            let across = Point::new(-along.y, along.x) * (1. / long.max(f32::EPSILON));
            let bend = across * (long.min(longest) * dice.around(0.42));
            finer.extend([(ends[0] + ends[1]) * 0.5 + bend, ends[1]]);
        }
        line = finer;
    }
    line
}

impl CyberTrace {
    fn strike(go: &Move, wait: f32, crowd: &mut Crowd<Self>, dice: &mut Dice) {
        let strength = 1. - wait / 20.;
        let longest = 170. * go.look.unit;
        let trunk = jagged(go.from - go.to, Point::default(), longest, dice);
        for _ in 0..3 {
            let root = trunk[dice.between(4., trunk.len() as f32 - 6.) as usize];
            let reach = go.by().length() * dice.between(0.12, 0.3);
            let heading = go.angle() + dice.around(2.);
            let line = jagged(root, root + Point::toward(heading, reach), longest, dice);
            let bolt = Self::Bolt { line, width: 0.8 * strength };
            crowd.add(Item::new(bolt, go.to, 6.).after(wait));
        }
        let bolt = Self::Bolt { line: trunk, width: 1.9 * strength };
        crowd.add(Item::new(bolt, go.to, 8.).after(wait));
    }
}

impl Kind for CyberTrace {
    fn born(go: &Move, crowd: &mut Crowd<Self>, dice: &mut Dice) {
        let u = go.look.unit;
        let (wires, turns, length, life) = match go.pace {
            Pace::Held => (1, 2, 8., 16.),
            Pace::Step => (4, 2, 10., 28.),
            Pace::Jump => (9, 4, 17., 44.),
        };
        let start = dice.angle();
        for n in 0..wires {
            let heading = start + TAU * n as f32 / wires as f32;
            // 文字のすぐ上には引かない
            let root = Point::toward(heading, 7. * u);
            let line = wire(root, heading, turns, length * u, dice);
            let wait = if go.pace == Pace::Jump { 3. } else { 0. };
            crowd.add(Item::new(Self::Wire { line, tone: dice.pick(COLORS) }, go.to, life).after(wait));
        }
        if go.pace == Pace::Jump {
            STRIKES.iter().for_each(|wait| Self::strike(go, *wait, crowd, dice));
            crowd.add(Item::new(Self::Wave { reach: 46. * u }, go.to, 26.));
            crowd.add(Item::new(Self::Wave { reach: 24. * u }, go.from, 18.));
        }
    }

    fn shapes(item: &Item<Self>, look: &Look, out: &mut Vec<Shape>) {
        let (at, t, u) = (item.at, item.passed(), look.unit);
        let hot = |color: Color| if look.is_light { color } else { color.under(Color::WHITE.faded(0.75)) };
        match &item.kind {
            Self::Wire { line, tone } => {
                let color = tone.on(look.is_light);
                let (head, tail) = (eased(t * 2.6), between(t, 0.5, 1.));
                let line: Vec<_> = line.iter().map(|p| at + *p).collect();
                let drawn = part_of(&line, tail, head);
                let (Some(&first), Some(&end)) = (drawn.first(), drawn.last()) else { return };
                // 信号は、伸び切った後も配線を走る
                let signal = part_of(&line, 0., (t * 3.4 - 0.55).clamp(tail, 1.));
                out.extend(Shape::glowing(drawn, 1.3 * u, color.faded(0.9)));
                out.push(Shape::Light { at: first, radius: 1.1 * u, color });
                let spot = signal.last().copied().unwrap_or(end);
                out.push(Shape::Mist { at: spot, radius: 8. * u, color: color.faded(item.left()) });
                out.push(Shape::Light { at: spot, radius: 1.7 * u, color: hot(color) });
                if head >= 0.98 {
                    let pad = ring(end, 2.6 * u);
                    out.push(Shape::Stroke { points: pad, width: 1.1 * u, color });
                }
            }
            Self::Bolt { line, width } => {
                let points: Vec<_> = line.iter().map(|p| at + *p).collect();
                // 打った瞬間がいちばん明るい
                let (color, strength) = (CYAN.on(look.is_light), item.left().powf(0.7));
                for (times, faint) in [(7., 0.1), (3.2, 0.26)] {
                    let color = color.faded(faint * strength);
                    out.push(Shape::Stroke { points: points.clone(), width: width * times * u, color });
                }
                out.push(Shape::Stroke { points, width: width * u, color: hot(color).faded(strength) });
            }
            Self::Wave { reach } => {
                let corner = |n| at + Point::toward(FRAC_PI_4 * (n as f32 + 0.5), reach * eased(t));
                let points: Vec<_> = (0..=8).map(corner).collect();
                let color = CYAN.on(look.is_light).faded(item.left().powi(2));
                out.extend(Shape::glowing(points, 1.4 * u, color));
            }
        }
    }
}
