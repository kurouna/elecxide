//! 元: elecxzy `hooks/useLayout.dom.test.ts`、`core/WindowConfigRing.test.ts`

use editor::{Axis, Content, Layout, Rect, WindowId};
use testkit::Harness;

fn shape(h: &Harness) -> String {
    fn show(l: &Layout) -> String {
        match &l.content {
            Content::Window(id) => id.0.to_string(),
            Content::Split(axis, children) => {
                let inner: Vec<_> = children.iter().map(show).collect();
                format!("{}({})", if *axis == Axis::Row { "row" } else { "col" }, inner.join(" "))
            }
        }
    }
    show(h.editor.windows().layout())
}

fn after(keys: &str) -> Harness {
    let mut h = Harness::new("a|b");
    h.keys(keys);
    h
}

#[test]
fn splitting_and_closing() {
    assert_eq!(shape(&after("C-x 3 C-x 2")), "row(col(0 2) 1)");
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x 0")), "row(2 1)");
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x 1")), "0");
    assert_eq!(after("C-x 0").message(), "Attempt to delete the sole window");
}

#[test]
fn going_around() {
    let mut h = after("C-x 3 C-x 2 C-x o");
    assert_eq!(h.window(), WindowId(2));
    h.keys("M-o M-o");
    assert_eq!(h.window(), WindowId(0));
    h.keys("C-u - 1 C-x o");
    assert_eq!(h.window(), WindowId(1));
}

#[test]
fn each_window_has_its_own_cursor_and_follows_edits() {
    let mut h = Harness::new("ab|cd");
    h.keys("C-x 3 C-a x");
    assert_eq!(h.state(), "x|abcd");
    h.keys("C-x o");
    assert_eq!(h.state(), "xab|cd");
}

#[test]
fn rearranging() {
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x w t")), "col(row(0 2) 1)");
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x w f")), "row(1 col(0 2))");
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x w v")), "row(col(2 0) 1)");
    assert_eq!(shape(&after("C-x 3 C-x w r ArrowRight")), "col(0 1)");
    assert_eq!(shape(&after("C-x 2 C-x w r ArrowRight")), "row(1 0)");
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x w r ArrowRight C-x w r ArrowLeft")), "row(col(0 2) 1)");
}

#[test]
fn resizing_stops_before_vanishing() {
    let mut h = after("C-x 3");
    let width = |h: &Harness| h.frame().windows[0].rect.width;
    let before = width(&h);
    h.keys("C-x }");
    assert!(width(&h) > before);
    h.keys("C-u 9 9 C-x }");
    let rects = h.frame().windows;
    assert!(rects[1].rect.width > 0.);
    assert_eq!(h.keys("C-x }").message(), "Cannot resize this window");
    h.keys("C-x +");
    assert_eq!(width(&h), before);
    assert_eq!(h.keys("C-x ^").message(), "Cannot resize this window");
}

#[test]
fn winner_goes_back_and_forth() {
    let mut h = after("C-x 3 C-x 2 C-x 1 C-c ArrowLeft");
    assert_eq!(shape(&h), "row(col(0 2) 1)");
    h.keys("C-c ArrowLeft C-c ArrowLeft");
    assert_eq!(shape(&h), "0");
    h.keys("C-c ArrowRight C-c ArrowRight");
    assert_eq!(shape(&h), "row(col(0 2) 1)");
}

#[test]
fn repeated_resizing_is_one_step_back() {
    let mut h = after("C-x 3");
    let before = h.frame().windows[0].rect;
    h.keys("C-x } C-x } C-x } C-c ArrowLeft");
    assert_eq!((shape(&h).as_str(), h.frame().windows[0].rect), ("row(0 1)", before));
}

#[test]
fn moving_the_cursor_is_not_a_layout_change() {
    let mut h = after("C-x 3 C-f C-x o C-a C-c ArrowLeft");
    assert_eq!(shape(&h), "0");
    assert_eq!(
        h.keys("C-c ArrowLeft C-c ArrowLeft C-c ArrowLeft").message(),
        "No further window configuration"
    );
}

#[test]
fn a_killed_buffer_does_not_come_back() {
    let mut h = Harness::new("1|");
    h.open("two.txt", "2|");
    h.keys("C-x 3 C-x b Enter C-x k Enter C-c ArrowLeft C-c ArrowLeft");
    assert!(h.frame().windows.iter().all(|w| w.mode_line.name != "test.txt"));
}

#[test]
fn rects_fill_the_area() {
    let h = after("C-x 3 C-x 2 C-x o C-x 3");
    let area = Rect { x: 0., y: 0., width: 100., height: 40. };
    let rects = h.editor.windows().rects(area);
    let sum: f32 = rects.iter().map(|(_, r)| r.width * r.height).sum();
    assert_eq!(rects.len(), 4);
    assert!((sum - 4000.).abs() < 1.);
}
