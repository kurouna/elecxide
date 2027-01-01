//! 表示の移り変わりから、カーソルと演出の動きを求める。

use std::time::Duration;

use editor::{Cells, Edits, Frame, HostEvent, Input, Request, Sizes};
use effects::{Choice, OFF, Point, Seen, Stage};
use style::Color;
use testkit::Harness;
use ui_gpui::layout::follow::{Place, Shown, seen};
use ui_gpui::layout::geometry::Geometry;

const G: Geometry = Geometry { width: 100., height: 225., tab_scroll: 0. };
const LINE: f32 = 10.;
const CELLS: Cells = Cells { tab_width: 4 };

fn harness(lines: usize) -> Harness {
    let text: Vec<_> = (0..lines).map(|n| format!("line {n}")).collect();
    let mut h = Harness::new(&format!("|{}", text.join("\n")));
    let _ = h.send(Input::Resize {
        width: G.width,
        height: G.height,
        line_height: LINE,
        sizes: Sizes {
            tabs: 14.,
            mode_line: 12.,
            bottom: 13.,
            bottom_margin: 1.,
            text_margin: 1.,
            text_edge: 0.,
            list_line: 1.,
            list_margin: 1.,
        },
    });
    h
}

fn follow(old: &Frame, new: &Frame) -> Seen<Place> {
    let shown = |frame| Shown { frame, geometry: G };
    let caret = G.caret(new, &CELLS);
    seen(Some(shown(old)), shown(new), caret.as_ref(), Color(0xFF)).expect("カーソル")
}

/// `keys` の前後の表示。
fn after(h: &mut Harness, keys: &str) -> Seen<Place> {
    let old = h.frame();
    h.keys(keys);
    follow(&old, &h.frame())
}

fn now(h: &Harness) -> Seen<Place> {
    follow(&h.frame(), &h.frame())
}

#[test]
fn moving_the_cursor_moves_no_text() {
    let mut h = harness(100);
    let before = now(&h).caret.expect("見える");
    let seen = after(&mut h, "C-n C-f");
    assert_eq!(seen.shift, Point::default());
    assert_eq!(seen.caret.expect("見える") - before, Point::new(1., 10.));
}

#[test]
fn a_scroll_carries_the_text() {
    let mut h = harness(100);
    h.keys("M-g g").type_text("50").keys("Enter C-l");
    let old = h.frame();
    let _ = h.send(Input::Scroll { window: h.window(), rows: 3. });
    assert_eq!(follow(&old, &h.frame()).shift, Point::new(0., -30.));
}

#[test]
fn a_far_jump_carries_it_off_the_screen() {
    let mut h = harness(1000);
    let down = after(&mut h, "M->");
    assert!(down.shift.y <= -G.height, "{:?}", down.shift);
    let up = after(&mut h, "M-<");
    assert!(up.shift.y >= G.height, "{:?}", up.shift);
}

#[test]
fn a_new_line_at_the_bottom_scrolls() {
    let mut h = harness(100);
    h.keys("M->");
    let seen = after(&mut h, &["Enter"; 20].join(" "));
    let rows = -seen.shift.y / LINE;
    assert!(rows > 0. && rows <= 20. && rows.fract() == 0., "{rows}");
}

/// 画面の上の端の 2 行が同じでも、行が画面より上に増えたとは取り違えない。
#[test]
fn a_blank_top_line_does_not_hide_a_scroll() {
    let mut h = harness(100);
    h.keys(&format!("M-> {}", ["Enter"; 5].join(" ")));
    let is_blank_on_top = |h: &Harness| h.frame().windows[0].rows[..2].iter().all(|row| row.text.is_empty());
    while !is_blank_on_top(&h) {
        h.keys("x Enter");
    }
    assert_eq!(after(&mut h, "x Enter").shift, Point::new(0., -LINE));
}

/// 下の端で改行して本文が送られても、滑らかに動くカーソルは上下に跳ねない。
#[test]
fn a_smooth_cursor_stays_on_the_bottom_line() {
    let mut h = harness(100);
    h.keys("M->");
    for n in 0..25 {
        h.keys("Enter").type_text(&n.to_string());
    }
    let mut stage = Stage::default();
    stage.choose(Choice { name: OFF, cat: 1, is_smooth: true });
    let before = now(&h);
    let y = before.caret.expect("見える").y;
    stage.show(Some(before), Duration::ZERO);
    let seen = after(&mut h, "Enter");
    assert_eq!(seen.shift.y, -LINE);
    stage.show(Some(seen), Duration::ZERO);
    assert!((0..200).all(|n| stage.caret(Duration::from_millis(n)).expect("見える").at.y == y));
}

#[test]
fn the_prompt_and_other_buffers_are_other_places() {
    let mut h = harness(10);
    let text = now(&h).key;
    assert!(matches!(text, Place::Pane(..)));
    let asked = after(&mut h, "M-x");
    assert_eq!((asked.key, asked.shift), (Place::Prompt, Point::default()));
    assert_eq!(asked.scene.pane.height, h.frame().bottom_rect.height);
    assert_eq!(after(&mut h, "C-g").key, text);
    h.keys("C-x b").type_text("*scratch*");
    assert_ne!(after(&mut h, "Enter").key, text);
}

#[test]
fn a_split_pane_has_its_own_place() {
    let mut h = harness(10);
    let first = after(&mut h, "C-x 2");
    let other = after(&mut h, "C-x o");
    assert_ne!(first.key, other.key);
    assert!(other.scene.pane.y > first.scene.pane.y);
}

#[test]
fn lines_added_above_the_screen_move_nothing() {
    let mut h = harness(200);
    h.keys("M->");
    let old = h.frame();
    let (buffer, seq) = (h.editor.view().buffer, h.editor.buffer().log().seq());
    let edits = vec![(0..0, "a\nb\nc\n".to_owned())];
    let _ = h.send(Input::Host(HostEvent::Edits(Edits { request: Request(0), buffer, seq, edits })));
    assert_eq!(follow(&old, &h.frame()).shift, Point::default());
}

/// 背の高い絵の段は、どれも同じ行の下にある。
#[test]
fn scrolling_inside_a_tall_picture_carries_it() {
    let mut h = harness(1);
    h.write("a.png", "90x900");
    h.open("a.md", &format!("|![one](a.png)\n\n{}", "text\n\n".repeat(40)));
    h.keys("C-c v");
    let window = h.window();
    for rows in [0.5, 3., 2.25, 6., -4., 7., -2.] {
        let old = h.frame();
        let _ = h.send(Input::Scroll { window, rows });
        let new = h.frame();
        let top = |f: &Frame| f.windows.iter().find(|w| w.id == window).expect("pane").pictures[0].row;
        assert!(top(&old) > -20 && top(&new) > -20, "絵が見えている");
        let shift = follow(&old, &new).shift;
        assert!((shift.y + rows as f32 * LINE).abs() < 0.01, "{rows}: {shift:?}");
    }
}

/// カーソルが見えていなくても、どのペインかと、その行の高さは分かる。
#[test]
fn a_caret_out_of_sight_still_has_a_pane() {
    let mut h = harness(100);
    h.keys("C-x 2");
    let window = h.window();
    let _ = h.send(Input::Scroll { window, rows: 30. });
    let mut frame = h.frame();
    let w = frame.windows.iter_mut().find(|w| w.is_active).expect("pane");
    w.rows.clear();
    let body = w.body;
    let seen = follow(&frame, &frame);
    assert_eq!((seen.caret, seen.scene.line_height), (None, LINE));
    let pane = seen.scene.pane;
    assert_eq!((pane.x, pane.y, pane.width, pane.height), (body.x, body.y, body.width, body.height));
}
