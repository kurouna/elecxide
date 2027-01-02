//! 右から左へ書く文字や、まとめて描かれる文字の位置。

use proptest::prelude::*;
use ui_gpui::layout::places::Places;

/// 幅 10 の文字を、画面の順に並べる。
fn places(text: &str, order: &[usize]) -> Places {
    let glyphs = order.iter().enumerate().map(|(i, at)| (*at, i as f32 * 10.));
    Places::new(text, order.len() as f32 * 10., glyphs)
}

#[test]
fn letters_in_order() {
    let p = places("abc", &[0, 1, 2]);
    assert_eq!([0, 1, 2, 3].map(|at| p.x_at(at)), [0., 10., 20., 30.]);
    assert_eq!([0., 9., 10., 29., 30.].map(|x| p.at_x(x)), [Some(0), Some(0), Some(1), Some(2), None]);
    assert_eq!(p.spans(&(1..3)), [(10., 30.)]);
    let empty = Places::new("", 0., []);
    assert_eq!((empty.x_at(0), empty.at_x(0.), empty.spans(&(0..0))), (0., None, vec![]));
}

/// `ab` の後に、右から左の 3 文字 (2, 4, 6) と `c`。
#[test]
fn letters_from_right_to_left() {
    let p = places("abאבגc", &[0, 1, 6, 4, 2, 8]);
    assert_eq!([0, 1, 2, 4, 6, 8, 9].map(|at| p.x_at(at)), [0., 10., 50., 40., 30., 50., 60.]);
    assert_eq!([25., 35., 45., 55.].map(|x| p.at_x(x)), [Some(6), Some(4), Some(2), Some(8)]);
    assert_eq!(p.spans(&(2..6)), [(30., 50.)]);
    assert_eq!(p.spans(&(1..4)), [(10., 20.), (40., 50.)], "画面では離れる");
    assert_eq!(p.spans(&(0..9)), [(0., 60.)]);
}

/// 段の全体が右から左でも、英字と数字は左から右に書く。間の記号は、周りに従う。
#[test]
fn a_letter_keeps_its_own_direction() {
    for last in ["a", "1"] {
        let p = places(&format!("אב{last}"), &[4, 2, 0]);
        assert_eq!([0, 2, 4, 5].map(|at| p.x_at(at)), [30., 20., 0., 10.], "{last}");
    }
    let p = places("א-ב", &[3, 2, 0]);
    assert_eq!([0, 2, 3, 5].map(|at| p.x_at(at)), [30., 20., 10., 0.]);
}

#[test]
fn letters_drawn_as_one() {
    // `fi` の合字の後に `a`
    let p = Places::new("fia", 30., [(0, 0.), (2, 20.)]);
    assert_eq!([0, 1, 2, 3].map(|at| p.x_at(at)), [0., 10., 20., 30.]);
    assert_eq!(p.spans(&(0..1)), [(0., 10.)]);
    assert_eq!(Places::new("a", 20., [(0, 4.), (0, 13.)]).x_at(0), 0., "内側に置いた絵");
    // 重ねた記号は、同じ位置を 2 度言う
    let p = Places::new("abcd", 20., [(0, 0.), (0, 5.), (3, 10.)]);
    assert_eq!([0, 3, 4].map(|at| p.x_at(at)), [0., 10., 20.]);
}

/// ヘブライ文字だけの段。1 文字は 2 バイト。
#[test]
fn a_row_with_only_letters_from_right_to_left() {
    let p = Places::new("שלום", 40., [(6, 0.), (4, 10.), (2, 20.), (0, 30.)]);
    assert_eq!([0, 2, 4, 6, 8].map(|at| p.x_at(at)), [40., 30., 20., 10., 0.], "終わりは左端");
    assert_eq!(p.width(), 40.);
    assert_eq!((p.span(&(0..2)), p.span(&(6..8))), ((30., 40.), (0., 10.)));
}

/// 隣に同じ向きの文字が無くても、向きは文字から分かる。
#[test]
fn a_single_letter_from_right_to_left() {
    let p = Places::new("a א b", 50., [(0, 0.), (1, 10.), (2, 20.), (4, 30.), (5, 40.)]);
    assert_eq!([0, 1, 2, 4, 5, 6].map(|at| p.x_at(at)), [0., 10., 30., 30., 40., 50.]);
    let alone = Places::new("א", 10., [(0, 0.)]);
    assert_eq!([0, 2].map(|at| alone.x_at(at)), [10., 0.]);
}

proptest! {
    /// どの並びでも、選んだ所の広さは文字の数に合い、押した所の文字は、そこに描かれている。
    #[test]
    fn every_order_is_covered(order in (1usize..12).prop_flat_map(|n| Just((0..n).collect::<Vec<_>>()).prop_shuffle()), a in 0usize..12, b in 0usize..12) {
        let n = order.len();
        let p = places(&"a".repeat(n), &order);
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

/// 折り返さない長い行を選んでも、文字ごとに初めから探し直さない。
#[test]
fn a_long_row_takes_time_in_proportion() {
    let text = "a".repeat(20_000);
    let p = places(&text, &(0..text.len()).collect::<Vec<_>>());
    stopwatch::within(std::time::Duration::from_millis(20), || {
        assert_eq!(p.spans(&(1..19_999)), [(10., 199_990.)]);
    });
}

/// 字の色や地が細かく分かれた長い段でも、色の数と文字の数を掛けた時間はかからない。
#[test]
fn many_ranges_take_one_pass() {
    let text = "a".repeat(20_000);
    let p = places(&text, &(0..text.len()).collect::<Vec<_>>());
    let ranges: Vec<_> = (0..10_000).map(|n| n * 2..n * 2 + 1).collect();
    stopwatch::within(std::time::Duration::from_millis(40), || {
        let all = p.all_spans(&ranges);
        assert_eq!((all.len(), all[1]), (10_000, (1, (20., 30.))));
    });
}
