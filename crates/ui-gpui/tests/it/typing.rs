//! OS の IME に見せる文字と位置。

use editor::Preedit;
use ui_gpui::layout::typing::{byte_of, marked, utf16_len};

fn preedit(text: &str, target: Option<std::ops::Range<usize>>) -> Preedit {
    Preedit { text: text.into(), target, ..Preedit::default() }
}

#[test]
fn positions_are_counted_in_utf16() {
    let s = "aあ😀b";
    assert_eq!(utf16_len(s), 5);
    assert_eq!(
        [0, 1, 2, 3, 4, 5, 9].map(|at| byte_of(s, at)),
        [0, 1, 4, 4, 8, 9, 9],
        "文字の途中は、その始まり"
    );
}

#[test]
fn the_marked_range() {
    let row = "x変換y";
    assert_eq!(marked(row, 7, &preedit("変換", None)), 1..7);
    assert_eq!(marked(row, 4, &preedit("変換", Some(3..6))), 1..7, "カーソルは対象の頭");
    assert_eq!(marked(row, 1, &preedit("", None)), 1..1);
}

/// 描いた後に段が変わっていても、文字の途中や段の外は指さない。
#[test]
fn a_place_outside_the_row_is_pulled_in() {
    assert_eq!(marked("あ", 10, &preedit("", None)), 3..3);
    assert_eq!(marked("あい", 4, &preedit("", None)), 3..3);
    assert_eq!(marked("あい", 9, &preedit("か", None)), 6..6);
}

/// 変換中の文字が折り返して、前後の段に続いている。
#[test]
fn a_range_that_wraps_is_cut_at_the_row() {
    assert_eq!(marked("換z", 3, &preedit("変換", None)), 0..3, "前の段から続く");
    assert_eq!(marked("x変", 1, &preedit("変換", Some(0..3))), 1..4, "次の段へ続く");
    assert_eq!(marked("", 0, &preedit("変換", Some(3..6))), 0..0);
}
