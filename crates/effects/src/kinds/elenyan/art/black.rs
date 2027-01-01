//! 黒猫。金色の目に、赤い首輪と鈴。

use style::Color;

use super::Part::{Body, Eyes, Leg, Tail};
use super::{Art, Sheet, bend, p};
use crate::shape::{curve, ellipse};

const FUR: Color = Color(0x2323_2eff);
const DEEP: Color = Color(0x1414_1aff);
const GOLD: Color = Color(0xffd7_00ff);
const AMBER: Color = Color(0xff9e_00ff);
const PUPIL: Color = Color(0x1a1a_24ff);
const PINK: Color = Color(0xff9f_b6ff);
const PALE: Color = Color(0xfdfd_ffff);
const COLLAR: Color = Color(0xff4b_5cff);
const MOUTH: Color = Color(0x4c4c_5eff);
const LEG: f32 = 5.6;
/// 黒い地でも形が分かるように付ける、細い縁 (elecxzy には無い)。
const EDGE: (f32, Color) = (1.2, Color(0x5a5a_78ff));

pub(super) fn draw() -> Art {
    let mut on = Sheet::default();
    let (fur, edge) = ((LEG, FUR), (LEG + 1.6, EDGE.1));
    on.limb(Leg(false), [p(19., 28.), p(18., 38.)], fur, edge);
    let tail = curve(p(13., 27.), p(7., 23.), p(6., 6.), p(12., 3.), 14);
    on.limb(Tail, tail.clone(), (5., FUR), (6.6, EDGE.1));
    on.line(Tail, tail, 1., PALE.faded(0.2));
    on.limb(Leg(true), [p(32., 28.), p(33., 38.)], fur, edge);
    on.outlined(Body, ellipse(p(29., 25.), 16., 10.), FUR, EDGE);
    on.outlined(Body, ellipse(p(47., 18.), 12., 11.5), FUR, EDGE);
    on.outlined(Body, [p(39., 9.), p(41.5, -0.5), p(46.5, 8.5)], FUR, EDGE);
    on.outlined(Body, [p(47.5, 8.5), p(52.5, -0.5), p(55., 9.)], FUR, EDGE);
    on.fill(Body, [p(40.5, 8.), p(42.2, 2.), p(45., 7.8)], PINK);
    on.fill(Body, [p(48.8, 7.8), p(51.8, 2.), p(53.5, 8.2)], PINK);
    on.line(Body, bend(p(37., 24.), p(41.5, 29.5), p(48., 28.6)), 2.2, COLLAR);
    on.fill(Body, ellipse(p(42.5, 28.6), 1.8, 1.8), GOLD);
    on.fill(Body, ellipse(p(42.5, 28.8), 0.6, 0.6), DEEP);
    for x in [38., 53.] {
        on.fill(Body, ellipse(p(x, 21.), 1.8, 1.), PINK.faded(0.4));
    }
    for x in [42.5, 51.5] {
        on.fill(Eyes, ellipse(p(x, 17.2), 2.8, 2.8), AMBER);
        on.fill(Eyes, ellipse(p(x, 17.2), 2.4, 2.4), GOLD);
        on.fill(Eyes, ellipse(p(x, 17.2), 0.6, 2.), PUPIL);
        on.fill(Eyes, ellipse(p(x + 0.9, 16.1), 0.7, 0.7), PALE);
    }
    let mouth = [bend(p(46., 20.), p(47., 21.), p(47.5, 20.)), bend(p(47.5, 20.), p(48., 21.), p(49., 20.))];
    on.line(Body, mouth.concat(), 1.1, MOUTH);
    for (from, to) in [
        (p(36., 17.), p(31., 16.5)),
        (p(35., 19.5), p(30., 20.)),
        (p(57., 17.), p(62., 16.5)),
        (p(56., 19.5), p(61., 20.)),
    ] {
        on.line(Body, [from, to], 0.8, PALE.faded(0.6));
    }
    on.limb(Leg(true), [p(22., 29.), p(21., 38.)], fur, edge);
    on.limb(Leg(false), [p(36., 29.), p(37., 38.)], fur, edge);
    Art { pieces: on.0, tail_root: p(13., 27.), hip: 28., eyes: 17.2 }
}
