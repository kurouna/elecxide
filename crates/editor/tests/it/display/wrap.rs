//! 折り返し。元: elecxzy `src/utils/wrap/*.test.ts`, `VisualLineCommands.test.ts`

use std::cell::Cell;
use std::ops::Range;

use editor::{Cells, Cursor, Input, Preedit, Row, TextMeasure, WindowFrame};
use proptest::prelude::*;
use settings::Settings;
use testkit::{Harness, SIZES};

/// 文字の幅で数えて、本文に使える桁と、余白 (左 1、右 2) とカーソルの 1 桁を足した幅。
const COLUMNS: usize = 78;
const WIDTH: f32 = COLUMNS as f32 + 4.;

fn wrapped(marked: &str) -> Harness {
    let mut h = Harness::new(marked);
    h.editor.configure(Settings { line_wrapping: true, ..Settings::default() });
    let _ = h.send(Input::Resize { width: WIDTH, height: 26., line_height: 1., sizes: SIZES });
    h
}

fn window(h: &Harness) -> WindowFrame {
    h.frame().windows.remove(0)
}

fn texts(h: &Harness) -> Vec<String> {
    window(h).rows.into_iter().map(|r| r.text).collect()
}

fn cursor(h: &Harness) -> (usize, usize) {
    let Cursor { row, byte, .. } = window(h).cursor.expect("visible");
    (row, byte)
}

fn scroll(h: &mut Harness, rows: f64) {
    let window = h.window();
    let _ = h.send(Input::Scroll { window, rows });
}

fn command(h: &mut Harness, name: &str) {
    h.keys("M-x").type_text(name).keys("Enter");
}

#[test]
fn a_long_line_becomes_rows() {
    let mut h = wrapped(&format!("|{}\nnext", "あ".repeat(100)));
    h.editor.configure(Settings { line_wrapping: true, line_numbers: true, ..Settings::default() });
    let rows = window(&h).rows;
    // 行番号の 5 桁とカーソルの 1 桁を引いた 74 桁に、全角が 37 字
    let shape = |r: &Row| (r.line, r.start, r.number, r.wraps);
    assert_eq!(
        rows.iter().map(shape).collect::<Vec<_>>(),
        [(0, 0, Some(1), true), (0, 111, None, true), (0, 222, None, false), (1, 0, Some(2), false)]
    );
}

#[test]
fn lines_are_cut_unless_asked() {
    let mut h = Harness::new(&format!("|{}\nnext", "a".repeat(200)));
    assert_eq!(window(&h).rows.len(), 2);
    command(&mut h, "toggle-truncate-lines");
    assert_eq!((window(&h).rows.len(), h.message()), (4, "Truncate long lines disabled"));
    command(&mut h, "toggle-truncate-lines");
    assert_eq!((window(&h).rows.len(), h.message()), (2, "Truncate long lines enabled"));
}

#[test]
fn vertical_motion_is_by_row_and_keeps_the_column() {
    let mut h = wrapped(&format!("abcde|fgh{}\nxy\n{}", "a".repeat(80), "b".repeat(100)));
    for expected in [(1, 5), (2, 2), (3, 5), (4, 5)] {
        h.keys("C-n");
        assert_eq!(cursor(&h), expected);
    }
    for expected in [(3, 5), (2, 2), (1, 5), (0, 5)] {
        h.keys("C-p");
        assert_eq!(cursor(&h), expected);
    }
    h.keys("C-e");
    assert_eq!(cursor(&h), (1, 88 - COLUMNS), "C-e は行の終わり");
    h.keys("C-a");
    assert_eq!(cursor(&h), (0, 0));
}

/// 段の終わりは次の段の始まりと同じ位置なので、段の中にとどまるには最後の文字の前に置く。
#[test]
fn a_column_past_the_row_stops_on_its_last_character() {
    let mut h = wrapped(&format!("{}|\n{}", "b".repeat(COLUMNS), "漢".repeat(60)));
    h.keys("C-n");
    assert_eq!(cursor(&h), (1, 38 * 3));
}

#[test]
fn the_break_belongs_to_the_next_row() {
    let mut h = wrapped(&format!("|{}", "a".repeat(100)));
    h.keys(&format!("C-u {} {} C-f", COLUMNS / 10, COLUMNS % 10));
    assert_eq!(cursor(&h), (1, 0));
}

#[test]
fn logical_lines_can_still_be_followed() {
    let mut h = wrapped(&format!("a|{}\nnext", "a".repeat(200)));
    command(&mut h, "next-logical-line");
    assert_eq!(cursor(&h), (3, 1));
    command(&mut h, "previous-logical-line");
    assert_eq!(cursor(&h), (0, 1));
}

#[test]
fn visual_line_mode_wraps_words_and_edits_rows() {
    let words = "word ".repeat(40);
    let mut h = Harness::new(&format!("|{words}\nnext"));
    command(&mut h, "visual-line-mode");
    assert_eq!(h.message(), "Visual line mode enabled");
    // 15 語で 75 桁。16 語めの「word」は 79 桁になって入らない
    assert_eq!(texts(&h)[0], "word ".repeat(15));
    h.keys("C-n C-e");
    assert_eq!(cursor(&h), (1, 74), "段の最後の文字の前");
    h.keys("C-a");
    assert_eq!(cursor(&h), (1, 0));
    h.keys("C-k");
    assert_eq!(h.text(), format!("{}\nnext", "word ".repeat(25)));
    command(&mut h, "visual-line-mode");
    assert_eq!(window(&h).rows.len(), 2);
}

#[test]
fn a_click_finds_the_row() {
    let mut h = wrapped(&format!("|{}\nnext", "a".repeat(200)));
    let mut click = |x: f32, y: f32| {
        let window = h.window();
        let _ = h.send(Input::Click { window, x, y, extend: false, clicks: 1 });
        cursor(&h)
    };
    assert_eq!(click(11.0, 1.5), (1, 10));
    assert_eq!(click(80.0, 1.5), (1, COLUMNS - 1), "段の右は、その段の最後の文字");
    assert_eq!(click(80.0, 3.5), (3, 4), "行の右は行末");
    assert_eq!(click(2.0, 20.), (3, 1), "本文より下は最後の段");
}

/// 横に送ってから折り返すと、押した所は、見えているとおりの文字になる。戻しても同じ。
#[test]
fn a_click_follows_a_change_of_wrapping() {
    let mut h = Harness::new(&format!("|{}\nnext", "0123456789".repeat(30)));
    h.keys("C-e");
    for _ in 0..3 {
        let window = &h.frame().windows[0];
        let rows = window.rows.iter().zip(0u8..);
        let row = rows.filter(|(r, _)| r.line == 0 && !r.text.is_empty()).last();
        let (row, y) = row.expect("row");
        let (row_start, scroll) = (row.start, row.scroll_x);
        let window = h.window();
        let (x, y) = (12., f32::from(y) + 0.5);
        let _ = h.send(Input::Click { window, x, y, extend: false, clicks: 1 });
        let _ = h.send(Input::Release);
        let gutter = h.frame().windows[0].gutter;
        let byte = row_start + (x - gutter + scroll).round() as usize;
        assert!(h.editor.view().cursor().abs_diff(byte) <= 1, "{} {byte}", h.editor.view().cursor());
        h.keys("C-e").command("toggle-truncate-lines");
    }
}

#[test]
fn text_being_composed_wraps_too() {
    let compose = |h: &mut Harness, n: usize| {
        let _ = h.send(Input::Preedit(Preedit { text: "か".repeat(n), ..Preedit::default() }));
    };
    let mut h = wrapped(&format!("{}|{}\nnext", "a".repeat(70), "b".repeat(20)));
    compose(&mut h, 10);
    let rows = texts(&h);
    assert_eq!(rows[0], format!("{}{}", "a".repeat(70), "か".repeat(4)));
    assert_eq!(rows[1], format!("{}{}", "か".repeat(6), "b".repeat(20)));
    assert_eq!((rows[2].as_str(), cursor(&h)), ("next", (1, 18)));

    // 画面の最後の段で変換を始めても、伸びた段が見える
    let mut h = wrapped(&format!("{}{}|", "x\n".repeat(60), "a".repeat(70)));
    compose(&mut h, 50);
    let w = window(&h);
    assert!(w.cursor.is_some_and(|c| c.row < 25), "{:?}", w.cursor);
}

#[test]
fn a_new_width_keeps_what_is_at_the_top() {
    let text: String = (0..200).map(|i| format!("{i} {}\n", "あいうえお".repeat(20))).collect();
    let mut h = wrapped(&format!("|{text}"));
    scroll(&mut h, 100.);
    let top = |h: &Harness| (window(h).rows[0].line, window(h).rows[0].start);
    let before = top(&h);
    for width in [40., 120., 33., 80.] {
        let _ = h.send(Input::Resize { width, height: 26., line_height: 1., sizes: SIZES });
        assert_eq!(top(&h).0, before.0);
        assert!(top(&h).1 <= before.1);
    }
}

/// 改行の無い巨大な 1 行も、短い行の並びと同じ動きになる。
#[test]
fn a_huge_single_line_scrolls_like_any_other() {
    let long = "0123456789".repeat(1_000_000);
    let mut h = wrapped(&format!("|{long}"));
    let position = |h: &Harness| {
        let w = window(h);
        (w.rows[0].start, w.hidden, w.rows.len())
    };
    scroll(&mut h, 2.5);
    assert_eq!(position(&h), (2 * COLUMNS, 0.5, 25));
    h.keys("C-n C-n");
    assert_eq!(cursor(&h).0, 1, "見えない所にあったカーソルは、見える所まで画面を戻す");
    for progress in [0.25, 0.5, 1.] {
        let window_id = h.window();
        let _ = h.send(Input::ScrollTo { window: window_id, progress });
        let (_, now) = window(&h).scroll.expect("long");
        assert!((now - progress).abs() < 1e-4, "{progress} {now}");
    }
    assert!(window(&h).rows.iter().any(|r| !r.wraps), "末尾まで見える");
    h.keys("M->");
    assert_eq!(cursor(&h).1, window(&h).rows[cursor(&h).0].text.len());
}

/// 段は隙間も重なりもなくつながる。
fn assert_rows_join(h: &Harness) {
    let text = h.editor.buffer().text().clone();
    for w in h.frame().windows {
        for pair in w.rows.windows(2) {
            let end = pair[0].start + pair[0].text.len();
            let expected = if pair[0].wraps { (pair[0].line, end) } else { (pair[0].line + 1, 0) };
            assert_eq!((pair[1].line, pair[1].start), expected);
        }
        for row in &w.rows {
            let start = text.line_start(row.line) + row.start;
            assert_eq!(text.slice(start..start + row.text.len()), row.text);
        }
    }
}

proptest! {
    #[test]
    fn rows_join_and_the_cursor_stays_visible(
        content in "([a-c ]{0,30}|[あ漢、。「]{0,40}|\t|\n|[a-z]{60,120}){0,40}",
        steps in prop::collection::vec((0..14usize, 1.0..200f32), 1..40),
    ) {
        let mut h = wrapped(&format!("|{content}"));
        for (step, n) in steps {
            let keys = ["C-n", "C-p", "C-v", "M-v", "C-e", "C-f", "M->", "M-<", "C-l", "Enter", "x", "C-d"];
            match keys.get(step) {
                Some(keys) => _ = h.keys(keys),
                None if step == 12 => scroll(&mut h, f64::from(n - 100.)),
                None => _ = h.send(Input::Resize { width: n, height: 26., line_height: 1., sizes: SIZES }),
            }
            assert_rows_join(&h);
            if step < 12 {
                prop_assert!(window(&h).cursor.is_some());
            }
        }
    }

    #[test]
    fn going_down_and_up_returns(content in "([a-c ]{0,200}|[あ漢、。]{0,90}|\n){1,30}", n in 1usize..20) {
        let mut h = wrapped(&format!("|{content}"));
        let mut seen = vec![h.editor.view().cursor()];
        for _ in 0..n {
            h.keys("C-n");
            seen.push(h.editor.view().cursor());
        }
        seen.dedup();
        for expected in seen.iter().rev() {
            prop_assert_eq!(h.editor.view().cursor(), *expected);
            h.keys("C-p");
        }
    }
}

/// 幅を測った回数を数える。
struct Counting(Cells, Cell<usize>);

impl TextMeasure for Counting {
    fn x_at(&self, line: &str, byte: usize) -> f32 {
        self.0.x_at(line, byte)
    }

    fn width(&self, line: &str) -> f32 {
        self.0.width(line)
    }

    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32) {
        self.0.span(line, range)
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        self.0.byte_at(line, x)
    }

    fn advance(&self, grapheme: &str) -> f32 {
        self.1.set(self.1.get() + 1);
        self.0.advance(grapheme)
    }
}

#[test]
fn a_frame_measures_each_line_once() {
    let line = "word".repeat(60) + "\n";
    let h = wrapped(&format!("|{}", line.repeat(500)));
    let measure = Counting(Cells { tab_width: 4 }, Cell::new(0));
    let frame = h.editor.frame(&measure);
    let shown: usize = frame.windows[0].rows.iter().map(|r| r.text.len()).sum();
    // 見えている分と、末尾の 1 画面。どちらも、端の行は見えない段まで測る
    let limit = 2 * (shown + 2 * line.len());
    assert!(measure.1.get() <= limit, "{} 回測った。{limit} 回までのはず", measure.1.get());
}

/// 見えていたカーソルは、幅が変わっても、サイドバーが開いても、見えたまま。
#[test]
fn a_new_width_keeps_the_cursor_in_sight() {
    let text: String = (0..60).map(|i| format!("{i} {}\n", "あいうえお ".repeat(20))).collect();
    for down in [0, 5, 9] {
        let mut h = wrapped(&format!("|{text}"));
        (0..down).for_each(|_| _ = h.keys("C-n C-n"));
        assert!(window(&h).cursor.is_some());
        for width in [40., 120., 25., 80.] {
            let _ = h.send(Input::Resize { width, height: 26., line_height: 1., sizes: SIZES });
            assert!(window(&h).cursor.is_some(), "{down} {width}");
        }
        h.command("toggle-workspace-sidebar");
        let frame = h.frame();
        let text = frame.windows.iter().find(|w| !w.is_panel).expect("text");
        assert!(text.cursor.is_some(), "{down}");
    }
}
