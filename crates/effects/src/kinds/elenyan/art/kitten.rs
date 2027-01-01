//! アプリコット色の子猫。

use style::Color;

use super::Part::{Body, Eyes, Leg, Tail};
use super::{Art, Sheet, bend, p};
use crate::shape::{curve, ellipse};

const FUR: Color = Color(0xffd1_a9ff);
const STRIPE: Color = Color(0xe28c_47ff);
const LINE: Color = Color(0x5c38_26ff);
const EYE: Color = Color(0x4a2f_22ff);
const PINK: Color = Color(0xffb2_c1ff);
/// 輪郭の太さ。
const EDGE: (f32, Color) = (1.6, LINE);
/// 足と尻尾の、毛と輪郭。
const LIMB: [(f32, Color); 2] = [(3., FUR), (6., LINE)];

pub(super) fn draw() -> Art {
    let mut on = Sheet::default();
    let [fur, edge] = LIMB;
    on.limb(Leg(false), [p(17., 27.), p(17., 38.)], fur, edge);
    let tail = [
        curve(p(14., 27.), p(14., 19.), p(13., 9.), p(13., 5.), 10),
        curve(p(13., 5.), p(13., 3.), p(11., 4.), p(12., 7.), 10),
    ];
    on.limb(Tail, tail.concat(), fur, edge);
    on.limb(Leg(true), [p(30., 27.), p(30., 38.)], fur, edge);
    on.outlined(Body, ellipse(p(28., 24.), 14., 10.5), FUR, EDGE);
    on.outlined(Body, ellipse(p(46., 18.), 12., 10.5), FUR, EDGE);
    on.outlined(Body, [p(36., 11.), p(37., 2.), p(43., 8.)], FUR, EDGE);
    on.outlined(Body, [p(47., 8.), p(53., 2.), p(54., 11.)], FUR, EDGE);
    on.fill(Body, [p(38., 9.5), p(38.5, 4.5), p(41.5, 8.)], PINK);
    on.fill(Body, [p(48.5, 8.), p(51.5, 4.5), p(52.2, 9.5)], PINK);
    for (from, a, to, width) in [
        (p(26., 15.), p(24., 20.), p(25., 24.), 2.),
        (p(30., 15.), p(29., 20.), p(30., 23.), 2.),
        (p(43., 9.), p(45., 12.), p(47., 9.), 1.5),
        (p(37., 17.), p(39., 18.), p(39., 19.), 1.5),
        (p(55., 17.), p(53., 18.), p(53., 19.), 1.5),
    ] {
        on.line(Body, bend(from, a, to), width, STRIPE);
    }
    for x in [38., 53.] {
        on.fill(Body, ellipse(p(x, 20.), 2., 1.2), PINK.faded(0.6));
    }
    for x in [41.5, 50.5] {
        on.fill(Eyes, ellipse(p(x, 16.), 2.2, 2.2), EYE);
        on.fill(Eyes, ellipse(p(x + 0.8, 15.2), 0.7, 0.7), Color::WHITE);
    }
    on.fill(Body, [p(45.5, 17.5), p(46.5, 17.5), p(46., 18.1)], PINK);
    let mouth =
        [bend(p(44., 19.2), p(45., 20.2), p(46., 18.8)), bend(p(46., 18.8), p(47., 20.2), p(48., 19.2))];
    on.line(Body, mouth.concat(), 1.3, LINE);
    for (from, to) in [
        (p(36., 17.), p(31., 16.5)),
        (p(35., 19.5), p(30., 20.)),
        (p(56., 17.), p(61., 16.5)),
        (p(55., 19.5), p(60., 20.)),
    ] {
        on.line(Body, [from, to], 1.1, LINE.faded(0.7));
    }
    on.limb(Leg(true), [p(22., 27.), p(21., 38.)], fur, edge);
    on.limb(Leg(false), [p(34., 27.), p(34., 38.)], fur, edge);
    Art { pieces: on.0, tail_root: p(14., 27.), hip: 27., eyes: 16. }
}
