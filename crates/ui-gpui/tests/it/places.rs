//! 右から左へ書く文字や、まとめて描かれる文字の位置。

use proptest::prelude::*;
use ui_gpui::layout::places::Places;

/// 幅 10 の文字を、画面の順に並べる。
fn places(len: usize, order: &[usize]) -> Places {
    let glyphs = order.iter().enumerate().map(|(i, at)| (*at, i as f32 * 10.));
    Places::new(len, order.len() as f32 * 10., glyphs)
}

#[test]
fn letters_in_order() {
    let p = places(3, &[0, 1, 2]);
    assert_eq!([0, 1, 2, 3].map(|at| p.x_at(at)), [0., 10., 20., 30.]);
    assert_eq!([0., 9., 10., 29., 30.].map(|x| p.at_x(x)), [Some(0), Some(0), Some(1), Some(2), None]);
    assert_eq!(p.spans(&(1..3)), [(10., 30.)]);
    let empty = Places::new(0, 0., []);
    assert_eq!((empty.x_at(0), empty.at_x(0.), empty.spans(&(0..0))), (0., None, vec![]));
}

/// `ab` の後に、右から左の 3 文字 (2, 3, 4) と `c`。
#[test]
fn letters_from_right_to_left() {
    let p = places(6, &[0, 1, 4, 3, 2, 5]);
    assert_eq!([0, 1, 2, 3, 4, 5, 6].map(|at| p.x_at(at)), [0., 10., 50., 40., 30., 50., 60.]);
    assert_eq!([25., 35., 45., 55.].map(|x| p.at_x(x)), [Some(4), Some(3), Some(2), Some(5)]);
    assert_eq!(p.spans(&(2..4)), [(30., 50.)]);
    assert_eq!(p.spans(&(1..3)), [(10., 20.), (40., 50.)], "画面では離れる");
    assert_eq!(p.spans(&(0..6)), [(0., 60.)]);
}

#[test]
fn letters_drawn_as_one() {
    // `fi` の合字の後に `a`
    let p = Places::new(3, 30., [(0, 0.), (2, 20.)]);
    assert_eq!([0, 1, 2, 3].map(|at| p.x_at(at)), [0., 10., 20., 30.]);
    assert_eq!(p.spans(&(0..1)), [(0., 10.)]);
    assert_eq!(Places::new(1, 20., [(0, 4.), (0, 13.)]).x_at(0), 0., "内側に置いた絵");
    // 重ねた記号は、同じ位置を 2 度言う
    let p = Places::new(4, 20., [(0, 0.), (0, 5.), (3, 10.)]);
    assert_eq!([0, 3, 4].map(|at| p.x_at(at)), [0., 10., 20.]);
}

proptest! {
    /// どの並びでも、選んだ所の広さは文字の数に合い、押した所の文字は、そこに描かれている。
    #[test]
    fn every_order_is_covered(order in (1usize..12).prop_flat_map(|n| Just((0..n).collect::<Vec<_>>()).prop_shuffle()), a in 0usize..12, b in 0usize..12) {
        let n = order.len();
        let p = places(n, &order);
        let range = a.min(b).min(n)..a.max(b).min(n);
        let width: f32 = p.spans(&range).iter().map(|(l, r)| r - l).sum();
        prop_assert_eq!(width, range.len() as f32 * 10.);
        for (i, at) in order.iter().enumerate() {
            prop_assert_eq!(p.at_x(i as f32 * 10. + 5.), Some(*at));
            let x = p.x_at(*at);
            prop_assert!(x == i as f32 * 10. || x == (i + 1) as f32 * 10.);
        }
    }
}
