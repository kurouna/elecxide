//! 白猫。左右で色の違う目と、水色の大きなリボン。

use style::Color;

use super::Part::{Body, Eyes, Leg, Tail};
use super::{Art, Sheet, bend, p};
use crate::shape::{curve, ellipse};

const LINE: Color = Color(0xa2a5_c2ff);
const BLUE: Color = Color(0x439b_ffff);
const TOPAZ: Color = Color(0xffb0_00ff);
const PUPIL: Color = Color(0x1c1e_30ff);
const PINK: Color = Color(0xff9f_b6ff);
const RIBBON: Color = Color(0x5ec6_ffff);
const BELL: Color = Color(0xffd7_00ff);
const EDGE: (f32, Color) = (1.6, LINE);
/// 太い足の、毛と輪郭。
const LIMB: [(f32, Color); 2] = [(5., Color::WHITE), (8., LINE)];

pub(super) fn draw() -> Art {
    let mut on = Sheet::default();
    let [fur, edge] = LIMB;
    on.limb(Leg(false), [p(21., 29.), p(20., 37.)], fur, edge);
    let tail = [
        curve(p(16., 27.), p(6., 28.), p(3., 17.), p(9., 13.), 10),
        curve(p(9., 13.), p(11., 11.), p(14., 13.), p(12., 17.), 10),
    ];
    on.limb(Tail, tail.concat(), (5.5, Color::WHITE), (8.2, LINE));
    on.limb(Leg(true), [p(33., 29.), p(34., 37.)], fur, edge);
    on.outlined(Body, ellipse(p(30., 24.), 15., 11.5), Color::WHITE, EDGE);
    on.outlined(Body, ellipse(p(46., 18.), 12.5, 12.), Color::WHITE, EDGE);
    on.outlined(Body, [p(38., 9.), p(40.5, -0.5), p(45.5, 8.5)], Color::WHITE, EDGE);
    on.outlined(Body, [p(46.5, 8.5), p(51.5, -0.5), p(54., 9.)], Color::WHITE, EDGE);
    on.fill(Body, [p(39.5, 8.), p(41.2, 2.), p(44., 7.8)], PINK);
    on.fill(Body, [p(47.8, 7.8), p(50.8, 2.), p(52.5, 8.2)], PINK);
    for x in [38., 53.] {
        on.fill(Body, ellipse(p(x, 21.), 2., 1.2), PINK.faded(0.55));
    }
    for (x, color) in [(42.2, BLUE), (51.2, TOPAZ)] {
        on.fill(Eyes, ellipse(p(x, 17.2), 2.4, 2.4), color);
        on.fill(Eyes, ellipse(p(x, 17.2), 1.4, 1.4), PUPIL);
        on.fill(Eyes, ellipse(p(x + 0.9, 16.1), 0.6, 0.6), Color::WHITE);
    }
    on.fill(Body, [p(46.3, 18.5), p(47.1, 18.5), p(46.7, 19.)], PINK);
    let mouth = [
        bend(p(44.8, 20.1), p(45.8, 21.1), p(46.7, 19.7)),
        bend(p(46.7, 19.7), p(47.6, 21.1), p(48.6, 20.1)),
    ];
    on.line(Body, mouth.concat(), 1.3, LINE);
    for (from, to) in [
        (p(35., 17.), p(30., 16.5)),
        (p(34., 19.5), p(29., 20.)),
        (p(57., 17.), p(62., 16.5)),
        (p(56., 19.5), p(61., 20.)),
    ] {
        on.line(Body, [from, to], 1., LINE.faded(0.75));
    }
    on.limb(Leg(true), [p(24., 30.), p(23., 37.)], fur, edge);
    on.limb(Leg(false), [p(39., 30.), p(40., 37.)], fur, edge);
    // 顔の下で結ぶ
    for side in [-1., 1.] {
        let knot = p(43.5, 29.6);
        let at = |x: f32, y: f32| knot + p(x * side, y);
        let bow = [
            bend(knot, at(4., -5.5), at(7.2, -3.)),
            bend(at(7.2, -3.), at(8., 0.5), at(6.4, 3.)),
            bend(at(6.4, 3.), at(3.5, 3.5), knot),
        ];
        on.outlined(Body, bow.concat(), RIBBON, (0.9, LINE));
    }
    on.fill(Body, ellipse(p(43.5, 29.6), 1.7, 1.7), BELL);
    Art { pieces: on.0, tail_root: p(16., 27.), hip: 29., eyes: 17.2 }
}
