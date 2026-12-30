//! 本文に無い段と文字を混ぜた表示。

use editor::{Block, BlockRow, Input, Preedit, Side, WindowFrame};
use proptest::prelude::*;
use settings::Settings;
use testkit::Harness;

fn harness(marked: &str, line_wrapping: bool) -> Harness {
    let mut h = Harness::new(marked);
    h.editor.configure(Settings { line_wrapping, ..Settings::default() });
    h
}

fn block(line: usize, side: Side, rows: &[&str]) -> Block {
    let rows = rows.iter().map(|&text| BlockRow { text: text.into(), ..BlockRow::default() });
    Block { line, side, rows: rows.collect() }
}

fn set(h: &mut Harness, blocks: Vec<Block>) {
    let window = h.window();
    h.editor.set_blocks(window, "test", blocks);
    let _ = h.send(Input::Scroll { window, rows: 0. });
}

fn window(h: &Harness) -> WindowFrame {
    h.frame().windows.remove(0)
}

fn texts(h: &Harness) -> Vec<String> {
    window(h).rows.into_iter().map(|r| r.text).collect()
}

fn scroll(h: &mut Harness, rows: f64) {
    let window = h.window();
    let _ = h.send(Input::Scroll { window, rows });
}

fn compose(h: &mut Harness, text: &str) {
    let _ = h.send(Input::Preedit(Preedit { text: text.into(), ..Preedit::default() }));
}

#[test]
fn rows_are_added_above_and_below_a_line() {
    let mut h = harness("one\n|two\nthree", false);
    set(
        &mut h,
        vec![
            block(1, Side::Below, &["b1", "b2"]),
            block(1, Side::Above, &["a"]),
            block(0, Side::Above, &["t"]),
        ],
    );
    assert_eq!(texts(&h), ["t", "one", "a", "two", "b1", "b2", "three"]);
    let w = window(&h);
    assert_eq!(w.cursor.map(|c| c.row), Some(3));
    let inserted: Vec<_> = w.rows.iter().map(|r| r.is_inserted).collect();
    assert_eq!(inserted, [true, false, true, false, true, true, false]);

    set(&mut h, vec![]);
    assert_eq!(texts(&h), ["one", "two", "three"]);
}

#[test]
fn the_cursor_passes_over_added_rows() {
    for line_wrapping in [false, true] {
        let mut h = harness("o|ne\ntwo\nthree", line_wrapping);
        set(&mut h, vec![block(0, Side::Below, &["x", "y"]), block(1, Side::Below, &["z"])]);
        h.keys("C-n");
        assert_eq!(h.state(), "one\nt|wo\nthree");
        h.keys("C-n");
        assert_eq!(h.state(), "one\ntwo\nt|hree");
        h.keys("C-u 2 C-p");
        assert_eq!(h.state(), "o|ne\ntwo\nthree");
    }
}

#[test]
fn a_click_on_an_added_row_goes_beside_it() {
    let mut h = harness("|one\ntwo", false);
    set(&mut h, vec![block(0, Side::Below, &["x"]), block(1, Side::Above, &["y"])]);
    let window = h.window();
    for (y, state) in [(0.5, "on|e\ntwo"), (1.5, "on|e\ntwo"), (2.5, "one\ntw|o"), (3.5, "one\ntw|o")] {
        let _ = h.send(Input::Click { window, x: 3.1, y, extend: false, clicks: 1 });
        assert_eq!(h.state(), state, "{y}");
    }
}

#[test]
fn added_rows_follow_their_line() {
    let mut h = harness("|one\ntwo", false);
    set(&mut h, vec![block(1, Side::Above, &["x"])]);
    h.type_text("a").keys("Enter");
    assert_eq!(texts(&h), ["a", "one", "x", "two"]);
}

#[test]
fn text_being_composed_is_not_in_the_buffer() {
    let mut h = harness("a|b", false);
    compose(&mut h, "かな");
    let w = window(&h);
    assert_eq!((w.rows[0].text.as_str(), w.cursor.map(|c| c.byte)), ("aかなb", Some(7)));
    assert_eq!(h.text(), "ab");
    // 差し込みの中を押しても、本文の位置になる
    let window = h.window();
    let _ = h.send(Input::Click { window, x: 4.6, y: 0.5, extend: false, clicks: 1 });
    assert_eq!(h.editor.view().cursor(), 1);
}

#[test]
fn colours_go_around_what_is_inserted() {
    let mut h = harness("ab¦cd|ef", false);
    h.keys("C-SPC C-b C-b");
    compose(&mut h, "字");
    let row = window(&h).rows.remove(0);
    let mut region: Vec<_> = row
        .spans
        .iter()
        .filter(|(_, f)| *f == style::Face::Region)
        .map(|(r, _)| &row.text[r.clone()])
        .collect();
    region.sort_unstable();
    assert_eq!((row.text.as_str(), region.concat().as_str()), ("ab字cdef", "cd"));
}

fn blocks_strategy() -> impl Strategy<Value = Vec<(usize, bool, usize)>> {
    prop::collection::vec((0..30usize, any::<bool>(), 1..5usize), 0..8)
}

/// 画面を 1 段ずつ送って集めた、すべての段。
fn all_rows(h: &mut Harness) -> Vec<editor::Row> {
    let window_id = h.window();
    let _ = h.send(Input::ScrollTo { window: window_id, progress: 0. });
    let mut rows = Vec::new();
    loop {
        let mut before = window(h);
        scroll(h, 1.);
        let after = window(h);
        // 末尾より先へは、端数を残して止まる
        if after == before || after.hidden > 0. {
            rows.append(&mut before.rows);
            return rows;
        }
        rows.push(before.rows.swap_remove(0));
    }
}

proptest! {
    /// どの段もちょうど 1 度ずつ、上から順に現れる。
    #[test]
    fn every_row_appears_once_in_order(
        content in "([a-c]{0,9}|[あ漢、]{0,50}|[a-z]{60,120}|\n|\n){0,40}",
        blocks in blocks_strategy(),
        line_wrapping: bool,
        composing in "[か-こ]{0,60}",
        at in 0..500usize,
    ) {
        let mut h = harness(&format!("|{content}"), line_wrapping);
        let lines: Vec<&str> = content.split('\n').collect();
        let blocks: Vec<_> = blocks.into_iter().map(|(line, above, n)| {
            let side = if above { Side::Above } else { Side::Below };
            let rows: Vec<_> = (0..n).map(|i| format!("#{i}")).collect();
            block(line.min(lines.len() - 1), side, &rows.iter().map(String::as_str).collect::<Vec<_>>())
        }).collect();
        let at = h.editor.buffer().text().floor(at.min(content.len()));
        h.editor.select(None, at, &mut h.host);
        set(&mut h, blocks.clone());
        compose(&mut h, &composing);

        let mut expected = String::new();
        let joined = format!("{}{composing}{}", &content[..at], &content[at..]);
        for (n, line) in joined.split('\n').enumerate() {
            let mut add = |side| for b in blocks.iter().filter(|b| b.line == n && b.side == side) {
                b.rows.iter().for_each(|r| expected += &format!("{}\n", r.text));
            };
            add(Side::Above);
            expected += line;
            expected += "\n";
            let mut add = |side| for b in blocks.iter().filter(|b| b.line == n && b.side == side) {
                b.rows.iter().for_each(|r| expected += &format!("{}\n", r.text));
            };
            add(Side::Below);
        }
        let shown: String = all_rows(&mut h).iter().map(|r| r.text.clone() + if r.wraps { "" } else { "\n" }).collect();
        prop_assert_eq!(shown, expected);
    }

    /// 下へ送って同じだけ上へ戻すと元の所に戻り、割合で飛んだ先は、その割合の所になる。
    #[test]
    fn scrolling_is_reversible(
        content in "([a-z]{0,130}|[あ漢]{0,50}|\n){10,60}",
        blocks in blocks_strategy(),
        line_wrapping: bool,
        moves in prop::collection::vec(0.1..9f64, 1..12),
        progress in 0.0..=1f64,
    ) {
        let mut h = harness(&format!("|{content}"), line_wrapping);
        let last = content.matches('\n').count();
        set(&mut h, blocks.into_iter().map(|(line, above, n)| {
            block(line.min(last), if above { Side::Above } else { Side::Below }, &vec!["#"; n])
        }).collect());
        let start = window(&h);
        for n in &moves {
            scroll(&mut h, *n);
        }
        if window(&h).scroll.is_none_or(|(_, progress)| progress < 1.) {
            for n in moves.iter().rev() {
                scroll(&mut h, -n);
            }
            let back = window(&h);
            // 端数の足し引きの誤差で、ちょうど段の境目に戻らないことがある
            let position = |w: &WindowFrame| (w.rows[0].line, w.rows[0].start, w.rows[0].is_inserted);
            prop_assert!(position(&back) == position(&start) || back.hidden > 0.999 || back.hidden < 0.001);
        }
        let window_id = h.window();
        let _ = h.send(Input::ScrollTo { window: window_id, progress });
        if let Some((_, now)) = window(&h).scroll {
            prop_assert!((now - progress).abs() < 0.02, "{} {}", now, progress);
        }
    }

    /// 上下の移動は、足した段の有無で変わらない。
    #[test]
    fn added_rows_do_not_change_motion(
        content in "([a-c]{0,9}|[あ漢]{0,50}|[a-z]{60,120}|\n){1,30}",
        blocks in blocks_strategy(),
        line_wrapping: bool,
        moves in prop::collection::vec(prop_oneof!["C-n", "C-p", "C-f", "C-e", "C-u 3 C-n", "C-u 4 C-p"], 1..20),
    ) {
        let mut plain = harness(&format!("|{content}"), line_wrapping);
        let mut mixed = harness(&format!("|{content}"), line_wrapping);
        let last = content.matches('\n').count();
        set(&mut mixed, blocks.into_iter().map(|(line, above, n)| {
            block(line.min(last), if above { Side::Above } else { Side::Below }, &vec!["#"; n])
        }).collect());
        for keys in moves {
            plain.keys(&keys);
            mixed.keys(&keys);
            prop_assert_eq!(plain.state(), mixed.state());
            prop_assert!(window(&mixed).cursor.is_some());
        }
    }
}

#[test]
fn each_feature_replaces_only_its_own_blocks() {
    let mut h = Harness::new("a|\nb\n");
    let window = h.window();
    h.editor.set_blocks(window, "one", vec![block(0, Side::Below, &["1"])]);
    h.editor.set_blocks(window, "two", vec![block(1, Side::Below, &["2"])]);
    assert_eq!(texts(&h), ["a", "1", "b", "2", ""]);
    h.type_text("x");
    assert_eq!(texts(&h), ["ax", "1", "b", "2", ""]);
    h.keys("C-a Enter");
    assert_eq!(texts(&h), ["", "1", "ax", "b", "2", ""]);
    h.editor.set_blocks(window, "one", Vec::new());
    assert_eq!(texts(&h), ["", "ax", "b", "2", ""]);
}
