//! 段の組み方と、その中の動き。

use std::collections::BTreeSet;

use editor::{Input, Row};
use proptest::prelude::*;

use super::{drawn, preview, resize, window};

#[test]
fn a_document_is_laid_out_for_reading() {
    let source =
        "# Top\n\nsome *words* here\n\n- one two three four\n  - in\n- b\n\n> quoted text here\n\n---\nend\n";
    let h = preview(20, 40, source);
    let heading = window(&h).rows.remove(0);
    assert!(heading.arrangement.size > 1. && heading.number.is_none());
    assert_eq!(
        drawn(&h)[1..],
        [
            "",
            "some words here",
            "",
            "• one two three",
            "   four",
            "    ◦ in",
            "• b",
            "",
            "│ quoted text here",
            "",
            "────────────────────",
            "",
            "end"
        ]
    );
    assert_eq!(h.editor.buffer().name, "*Markdown Preview: a.md*");
}

#[test]
fn code_is_wrapped_anywhere_on_its_ground() {
    let h = preview(24, 40, "```\nlet abc = 1234567890 + 1234567890;\n\nx\n```\n");
    let ground = |s: &str| format!("▒{s}{}", "▒".repeat(23 - s.len()));
    assert_eq!(
        drawn(&h),
        [ground("let abc = 1234567890 +"), ground(" 1234567890;"), ground(""), ground("x")]
    );
    let codes = window(&h).codes;
    assert_eq!(codes.iter().map(|c| (c.rows.clone(), c.is_copied)).collect::<Vec<_>>(), [(0..4, false)]);
}

const TABLE: &str = "| Name | What it does for you | N |\n|:-|:-:|-:|\n| a | one two three four five six | 1 |\n| bb | x | 20 |\n";

#[test]
fn columns_are_lined_up_and_wrapped_inside() {
    assert_eq!(
        drawn(&preview(60, 40, TABLE)),
        [
            "Name      What it does for you      N_",
            "a     one two three four five six   1_",
            "bb                 x               20_"
        ]
    );
    assert_eq!(
        drawn(&preview(26, 40, TABLE)),
        [
            "Name  What it does for   N",
            "             you_",
            "a       one two three    1",
            "        four five six_",
            "bb            x         20_"
        ]
    );
}

#[test]
fn a_wide_pane_keeps_lines_readable() {
    let h = preview(180, 20, &"word ".repeat(60));
    let w = window(&h);
    assert!(w.rows.iter().all(|r| r.text.trim_end().len() <= 100), "長すぎる行は読みにくい");
    assert_eq!(w.gutter, 1. + 40., "真ん中に寄せる");
}

#[test]
fn a_narrow_pane_does_not_break() {
    for columns in [1, 5, 19, 20, 21] {
        let h = preview(columns, 10, &format!("# a\n\n> > - x y\n\n{TABLE}"));
        assert!(window(&h).rows.iter().any(|r| r.text.contains("Name")), "{columns}");
    }
}

/// 段の中の、カーソルの置かれる所。
fn spot(h: &testkit::Harness) -> (usize, f32) {
    let w = window(h);
    let cursor = w.cursor.expect("visible");
    let Row { text, arrangement, .. } = &w.rows[cursor.row];
    (cursor.row, arrangement.x_at(text, cursor.byte, &h.host))
}

/// 本文を 1 文字ずつ進むと、どの文字も見える段の違う所にあり、そこを押すと同じ文字に戻る。
fn assert_every_place_is_reachable(h: &mut testkit::Harness) {
    h.keys("M-<");
    let mut seen = BTreeSet::new();
    let len = h.text().len();
    loop {
        let at = h.editor.view().cursor();
        let (row, x) = spot(h);
        assert!(seen.insert((row, (x * 16.) as i64)), "{at} と同じ所がある");
        let w = window(h);
        let (x, y) = (w.gutter + x + 0.01, w.body.y + w.edge + row as f32 + 0.5);
        let _ = h.send(Input::Click { window: w.id, x, y, extend: false, clicks: 1 });
        assert_eq!(h.editor.view().cursor(), at, "{:?} の {row} 段 {x}", h.text());
        if at == len {
            return;
        }
        h.keys("C-f");
    }
}

#[test]
fn the_cursor_visits_every_cell() {
    let mut h = preview(26, 60, TABLE);
    assert_every_place_is_reachable(&mut h);
    h.keys("M-< C-n C-n C-n");
    assert!(h.state().contains("one two three |four"), "同じ横の位置の段へ {}", h.state());
    h.keys("C-n");
    assert!(h.state().contains("\n|bb") || h.state().contains("bb\t|x"), "{}", h.state());
}

fn table() -> impl Strategy<Value = String> {
    let cell = "([a-c]{1,9} ?|[あ漢]{1,6} ?){0,4}";
    prop::collection::vec(prop::collection::vec(cell, 3), 1..5).prop_map(|rows| {
        let line = |cells: &Vec<String>| format!("| {} |\n", cells.join(" | "));
        let body: String = rows[1..].iter().map(line).collect();
        format!("{}|-|:-:|-:|\n{body}", line(&rows[0]))
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn any_table_can_be_walked(source in table(), columns in 20..70usize) {
        assert_every_place_is_reachable(&mut preview(columns, 200, &source));
    }

    /// 上下に動いて戻ると、同じ段に戻る。送っても、段は重ならずに進む。
    #[test]
    fn rows_go_down_in_order(source in table(), text in "([a-z]{1,8} |[あ漢]{2,9}|\n\n){0,30}", columns in 20..50usize) {
        let mut h = preview(columns, 200, &format!("{text}\n\n{source}\n- {text}\n\n```\n{source}```\n"));
        h.keys("M-<");
        let all = window(&h).rows.len();
        let mut rows = vec![spot(&h).0];
        for _ in 1..all {
            h.keys("C-n");
            rows.push(spot(&h).0);
        }
        prop_assert_eq!(&rows, &(0..all).collect::<Vec<_>>());
        for row in (0..all - 1).rev() {
            h.keys("C-p");
            prop_assert_eq!(spot(&h).0, row);
        }
    }

    /// つまみを下へ動かして、上へ戻ることは無い。
    #[test]
    fn the_scrollbar_never_goes_back(source in table()) {
        let mut h = preview(20, 5, &format!("a\n\n{source}\n\nb"));
        let mut last = -1.;
        for step in 0..60 {
            let id = h.window();
            let _ = h.send(Input::ScrollTo { window: id, progress: f64::from(step) / 59. });
            let now = window(&h).scroll.map_or(0., |(_, at)| at);
            prop_assert!(now >= last - 1e-6, "{last} {now}");
            last = now;
        }
        resize(&mut h, 40, 9);
        prop_assert!(window(&h).rows.len() < 14);
    }
}
