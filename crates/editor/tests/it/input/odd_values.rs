//! UI や host から届く値が半端でも、落ちない。

use editor::{Input, Preedit};
use testkit::Harness;

/// 文字として届いた CRLF は LF にそろえて入り、カーソルは入れた文字のすぐ後ろに来る。
#[test]
fn text_with_crlf_leaves_the_cursor_after_it() {
    let mut h = Harness::new("|xyz");
    let _ = h.send(Input::Text("a\r\nb".into()));
    assert_eq!(h.state(), "a\nb|xyz");
}

fn check_frame(h: &Harness, what: &str) {
    let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let frame = h.frame();
        for w in &frame.windows {
            for row in &w.rows {
                assert!(row.spans.iter().all(|(s, _)| row.text.get(s.clone()).is_some()), "span");
            }
            if let Some(c) = w.cursor {
                assert!(w.rows[c.row].text.is_char_boundary(c.byte), "cursor");
            }
        }
    }));
    assert!(ok.is_ok(), "{what}");
}

#[test]
fn odd_values_from_the_ui_do_not_panic() {
    let mut h = Harness::new("あい|う\nabc\n");
    #[allow(clippy::reversed_empty_ranges)]
    let odd = [("かな", Some(3..0)), ("かな", Some(0..99)), ("か\nな", None)];
    for (text, target) in odd {
        let preedit = Preedit { text: text.into(), target: target.clone(), ..Preedit::default() };
        let _ = h.send(Input::Preedit(preedit));
        check_frame(&h, &format!("preedit {text:?} {target:?}"));
    }
    let _ = h.send(Input::Text("かな".into()));
    let window = h.window();
    for (width, height, line_height) in [
        (0., 0., 0.),
        (-5., -5., 16.),
        (f32::NAN, f32::NAN, f32::NAN),
        (3000., 2000., 0.5),
        (800., 600., 16.),
    ] {
        let _ = h.send(Input::Resize { width, height, line_height });
        check_frame(&h, &format!("resize {width} {height} {line_height}"));
        for rows in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, -1e300, 0.5] {
            let _ = h.send(Input::Scroll { window, rows });
            check_frame(&h, &format!("scroll {rows}"));
        }
        for progress in [f64::NAN, f64::INFINITY, -1., 2., 0.5] {
            let _ = h.send(Input::ScrollTo { window, progress });
            check_frame(&h, &format!("scroll to {progress}"));
        }
        for (x, y) in [(f32::NAN, f32::NAN), (f32::INFINITY, f32::NEG_INFINITY), (-1e9, 1e9), (3., 3.)] {
            let _ = h.send(Input::Click { window, x, y, extend: false, clicks: 3 });
            let _ = h.send(Input::Drag { window, x: y, y: x });
            check_frame(&h, &format!("click {x} {y}"));
        }
        h.keys("C-n C-v M-v C-l a");
        check_frame(&h, "keys");
    }
}

/// 変換中の文節の範囲が文字の途中を指していても、`Frame` の色の範囲は文字の境界に載る。
#[test]
fn a_preedit_target_is_put_on_character_boundaries() {
    let mut h = Harness::new("あい|う\n");
    let preedit = Preedit { text: "かな".into(), target: Some(1..2), ..Preedit::default() };
    let _ = h.send(Input::Preedit(preedit));
    check_frame(&h, "preedit target 1..2 in \"かな\"");
}
