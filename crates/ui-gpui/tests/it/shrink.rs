//! 大きな画像を、見える大きさの近くまで縮める。

use proptest::prelude::*;
use ui_gpui::layout::shrink::{halvings, shrink};

#[test]
fn a_picture_stays_at_least_as_large_as_shown() {
    for (whole, shown, expected) in [
        (100, 100, 0),
        (100, 51, 0),
        (100, 50, 1),
        (100, 26, 1),
        (100, 25, 2),
        (4000, 300, 3),
        (10, 1000, 0),
        (1, 0, 0),
    ] {
        assert_eq!(halvings((whole, whole), (shown, shown)), expected, "{whole} {shown}");
    }
    // 細い方の辺が無くならない
    assert_eq!(halvings((4000, 2), (100, 1)), 5);
}

#[test]
fn pixels_are_averaged_by_their_weight() {
    let row = |pixels: &[[u8; 4]]| pixels.concat();
    let two = row(&[[0, 0, 0, 255], [200, 100, 50, 255], [200, 100, 50, 255], [0, 0, 0, 255]]);
    assert_eq!(shrink(&two, (2, 2), 1), ((1, 1), vec![100, 50, 25, 255]));
    // 透けた所の色は、混ぜない
    let clear = row(&[[255, 255, 255, 0], [10, 20, 30, 255]]);
    assert_eq!(shrink(&clear, (2, 1), 1), ((1, 1), vec![10, 20, 30, 128]));
    // 端の余りも、捨てない
    let three = row(&[[0, 0, 0, 255], [100, 0, 0, 255], [40, 0, 0, 255]]);
    assert_eq!(shrink(&three, (3, 1), 1), ((2, 1), row(&[[50, 0, 0, 255], [40, 0, 0, 255]])));
}

proptest! {
    #[test]
    fn one_color_stays_the_same(width in 1..40u32, height in 1..40u32, by in 0..4u32, color: [u8; 3]) {
        let pixel = [color[0], color[1], color[2], 255];
        let ((w, h), out) = shrink(&pixel.repeat((width * height) as usize), (width, height), by);
        prop_assert_eq!((w, h), (width.div_ceil(1 << by), height.div_ceil(1 << by)));
        prop_assert_eq!(out, pixel.repeat((w * h) as usize));
    }
}
