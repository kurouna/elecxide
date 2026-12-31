//! 画面の押せる所。元: elecxzy `utils/{tabOrder,sidebarWidth}.test.ts`、`components/{FileTabs,ModeLine}.dom.test.ts`

use editor::{Action, Axis, BufferId, Effect, HostEvent, Input, Rect, Store, WindowId};
use proptest::prelude::*;
use serde_json::{Value, json};
use settings::Settings;
use testkit::{Harness, SIZES, root};

fn press(h: &mut Harness, window: Option<WindowId>, action: Action) {
    let _ = h.send(Input::Press { window, action });
}

/// モードラインの、右に出るもの。
fn right(h: &Harness, window: usize) -> Vec<(String, Option<Action>)> {
    let [_, right] = h.frame().windows[window].mode_line.segments();
    right.into_iter().map(|s| (s.text, s.action)).collect()
}

fn with_tabs() -> Harness {
    let mut h = Harness::with_settings(Settings { show_file_tabs: true, ..Settings::default() });
    for name in ["a.txt", "b.txt", "c.txt"] {
        h.open(name, "|x");
    }
    h
}

/// タブの名前。見ているものに `>` を付ける。
fn tabs(h: &Harness) -> String {
    let bar = h.frame().tabs.expect("tab bar");
    let shown = bar.tabs.iter().map(|t| format!("{}{}", if t.is_shown { ">" } else { "" }, t.title));
    shown.collect::<Vec<_>>().join(" ")
}

fn tab(h: &Harness, title: &str) -> BufferId {
    let bar = h.frame().tabs.expect("tab bar");
    bar.tabs.iter().find(|t| t.title == title).expect("tab").buffer
}

#[test]
fn parts_of_the_mode_line_run_commands() {
    let mut h = Harness::new("|abc");
    h.keys("C-x 3");
    let other = h.frame().windows[1].id;
    let parts = right(&h, 0);
    assert_eq!(parts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["UTF-8", "LF", "Text", "L:1 C:1"]);
    for (part, label) in parts.into_iter().zip(["Encoding: ", "Line terminator: ", "Mode: "]) {
        press(&mut h, Some(other), part.1.expect("action"));
        assert_eq!(h.window(), other, "押したペインに移る");
        assert_eq!(h.editor.prompt().expect("prompt").0, label);
        h.keys("C-g C-x o");
    }
    h.command("toggle-truncate-lines");
    let (text, action) = right(&h, 0).remove(3);
    assert_eq!(text, "Wrap");
    let window = h.window();
    press(&mut h, Some(window), action.expect("action"));
    assert_eq!(right(&h, 0).len(), 4);
    assert_eq!(right(h.command("visual-line-mode"), 0)[3].0, "Word");
}

#[test]
fn pressing_does_not_disturb_a_question() {
    let mut h = with_tabs();
    h.keys("C-x C-f");
    let a = tab(&h, "a.txt");
    press(&mut h, None, Action::Show(a));
    let window = h.window();
    press(&mut h, Some(window), Action::Command("set-encoding"));
    assert!(h.editor.prompt().expect("prompt").0.starts_with("Find file"));
    h.keys("C-g C-s").type_text("x");
    press(&mut h, None, Action::Show(a));
    assert!(!h.editor.is_searching(), "検索は、そこで終わる");
    assert_eq!(h.editor.buffer().name, "a.txt");
}

#[test]
fn the_mode_of_a_buffer_is_chosen() {
    let mut h = Harness::new("|abc");
    h.command("set-highlight-mode").type_text("rus").keys("Enter");
    assert_eq!((right(&h, 0)[2].0.as_str(), h.message()), ("Rust", "Mode: Rust"));
    h.keys("M-;");
    assert!(h.text().contains("//"));
}

#[test]
fn tabs_are_in_the_order_of_opening() {
    let mut h = with_tabs();
    assert_eq!(tabs(&h), "*scratch* a.txt b.txt >c.txt");
    h.keys("C-Tab");
    assert_eq!(tabs(&h), ">*scratch* a.txt b.txt c.txt", "端は反対側につながる");
    h.keys("C-S-Tab C-S-Tab");
    assert_eq!(tabs(&h), "*scratch* a.txt >b.txt c.txt", "使っても並びは変わらない");
    h.keys("C-x k Enter");
    assert!(!tabs(&h).contains("b.txt"));
    h.open("b.txt", "|x");
    assert_eq!(tabs(&h), "*scratch* a.txt c.txt >b.txt");
    h.keys("C-c y");
    assert_eq!(tabs(&h), "*scratch* a.txt c.txt >b.txt", "サイドバーは入らない");
    h.keys("q").command("toggle-file-tabs");
    assert!(h.frame().tabs.is_none());
    h.keys("C-Tab");
    assert_eq!(h.editor.buffer().name, "*scratch*", "隠していても巡れる");
}

#[test]
fn tabs_are_pressed_moved_and_closed() {
    let mut h = with_tabs();
    let (a, c) = (tab(&h, "a.txt"), tab(&h, "c.txt"));
    press(&mut h, None, Action::Show(a));
    assert_eq!(tabs(&h), "*scratch* >a.txt b.txt c.txt");
    let _ = h.send(Input::MoveTab { buffer: c, to: 0 });
    assert_eq!(tabs(&h), "c.txt *scratch* >a.txt b.txt");
    let _ = h.send(Input::MoveTab { buffer: c, to: 99 });
    assert_eq!(tabs(&h), "*scratch* >a.txt b.txt c.txt");
    press(&mut h, None, Action::Close(c));
    assert_eq!(tabs(&h), "*scratch* >a.txt b.txt", "見ていないものも閉じられる");
    h.type_text("y");
    assert!(h.frame().tabs.expect("tabs").tabs[1].is_modified);
    press(&mut h, None, Action::Close(a));
    assert!(h.editor.prompt().expect("prompt").0.contains("a.txt modified"));
    h.keys("n");
    assert!(tabs(&h).contains("a.txt"));
}

#[test]
fn borders_are_dragged() {
    let mut h = Harness::new("|a");
    h.keys("C-x 3 C-x 2");
    let rects = |h: &Harness| h.frame().windows.iter().map(|w| w.rect).collect::<Vec<_>>();
    let border = |h: &Harness, axis| {
        let all = h.frame().borders;
        all.into_iter().find(|b| b.axis == axis).expect("border")
    };
    let drag = |h: &mut Harness, axis, at, is_done| {
        let border = border(h, axis).id;
        let _ = h.send(Input::DragBorder { border, at, is_done });
    };
    drag(&mut h, Axis::Row, 60., false);
    assert!((rects(&h)[2].x - 60.).abs() < 1e-3);
    drag(&mut h, Axis::Column, 5., true);
    assert!((rects(&h)[1].y - 5.).abs() < 1e-3);
    drag(&mut h, Axis::Row, -500., true);
    assert!(rects(&h)[0].width > 1., "無くなるまでは動かない");
    let id = border(&h, Axis::Row).id;
    let _ = h.send(Input::ResetBorder { border: id });
    assert!((rects(&h)[2].x - 40.).abs() < 1e-3);
}

#[test]
fn the_width_of_the_sidebars_is_kept() {
    let mut h = Harness::new("|a");
    h.keys("C-c c");
    let width = |h: &Harness| h.frame().windows.iter().find(|w| w.is_panel).expect("panel").rect.width;
    let standard = width(&h);
    let id = h.frame().borders[0].id.clone();
    let _ = h.send(Input::DragBorder { border: id.clone(), at: 30., is_done: true });
    assert!((width(&h) - 30.).abs() < 1e-3);
    h.keys("q C-c c");
    assert!((width(&h) - 30.).abs() < 1e-3);
    let kept = h.effects.iter().rev().find_map(|e| match e {
        Effect::Remember { store: Store::State, key, value } if *key == "panelWidths" => Some(value.clone()),
        _ => None,
    });
    let state = json!({ "panelWidths": kept.unwrap_or(Value::Null), "pinnedPanels": ["recent-files"] });
    let mut other = Harness::new("|a");
    other.editor.restore(state.as_object().expect("object"));
    assert!((width(&other) - 30.).abs() < 1e-3, "次に起動したときも同じ");
    let _ = h.send(Input::ResetBorder { border: id });
    assert_eq!(width(&h), standard);
}

#[test]
fn dropped_files_are_opened() {
    let mut h = Harness::new("|test");
    h.write("one.txt", "1");
    h.write("two.txt", "2");
    h.keys("C-x 3");
    let other = h.frame().windows[1].id;
    let paths = ["one.txt", "two.txt"].map(|n| root().join(n)).to_vec();
    let _ = h.send(Input::Drop { window: Some(other), paths });
    assert_eq!((h.window(), h.text().as_str()), (other, "2"), "最後のものを見せる");
    assert!(h.editor.buffers().any(|(_, b)| b.name == "one.txt"));
}

#[test]
fn text_is_scaled() {
    let mut h = Harness::new("|a");
    h.command("text-scale-increase").command("text-scale-increase").command("text-scale-decrease");
    assert_eq!(h.editor.settings().font_size, Settings::default().font_size + 1);
    assert_eq!(h.message(), "Font size set to 15");
}

proptest! {
    /// 帯とペインは、いつも画面をすき間なく覆う。
    #[test]
    fn everything_fits_on_the_screen(
        keys in prop::collection::vec(prop_oneof![
            "C-x 2", "C-x 3", "C-x 0", "C-x o", "C-c c", "C-c y", "C-c b", "C-Tab",
        ], 0..12),
        drags in prop::collection::vec((any::<prop::sample::Index>(), -10f32..100.), 0..12),
    ) {
        let mut h = with_tabs();
        keys.iter().for_each(|key| _ = h.keys(key));
        for (n, at) in drags {
            let borders = h.frame().borders;
            if !borders.is_empty() {
                let border = n.get(&borders).id.clone();
                let _ = h.send(Input::DragBorder { border, at, is_done: true });
            }
            let frame = h.frame();
            let bar = frame.tabs.expect("tabs").rect;
            let all: Vec<Rect> = frame.windows.iter().map(|w| w.rect).chain([bar]).collect();
            prop_assert!(all.iter().all(|r| r.width > 0. && r.height > 0.), "{all:?}");
            let area: f32 = all.iter().map(|r| r.width * r.height).sum();
            prop_assert!((area - 80. * 25.).abs() < 0.1, "{all:?}");
        }
    }
}

/// 最小にしたウィンドウには、幅が無い。
#[test]
fn a_window_without_width_keeps_the_borders() {
    let mut h = Harness::new("|a");
    h.keys("C-c c");
    let id = h.frame().borders[0].id.clone();
    let width = |h: &Harness| h.frame().windows.iter().find(|w| w.is_panel).map(|w| w.rect.width);
    let before = width(&h);
    let _ = h.send(Input::Resize { width: 0., height: 0., line_height: 1., sizes: SIZES });
    for at in [0., 10., f32::NAN] {
        let _ = h.send(Input::DragBorder { border: id.clone(), at, is_done: true });
    }
    let _ = h.send(Input::Resize { width: 80., height: 25., line_height: 1., sizes: SIZES });
    assert!(before.is_some() && width(&h) == before);
}

/// 座標が数でなければ、ペインの境目は動かない。
#[test]
fn a_border_ignores_a_place_that_is_not_a_number() {
    let mut h = Harness::new("|a");
    h.keys("C-x 3");
    let id = h.frame().borders[0].id.clone();
    let _ = h.send(Input::DragBorder { border: id.clone(), at: 20., is_done: true });
    let widths = |h: &Harness| h.frame().windows.iter().map(|w| w.rect.width).collect::<Vec<_>>();
    let before = widths(&h);
    for at in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let _ = h.send(Input::DragBorder { border: id.clone(), at, is_done: true });
        assert_eq!(widths(&h), before, "{at}");
    }
}

/// 押している間に裏から問いが開いても、引いて選ぶのは押したペインの本文。
#[test]
fn dragging_goes_on_while_a_question_opens() {
    let mut h = Harness::new("abcdef\nghi|");
    h.type_text("x");
    let window = h.window();
    let _ = h.send(Input::Click { window, x: 0., y: 1000., extend: false, clicks: 1 });
    let _ = h.send(Input::Host(HostEvent::CloseRequested));
    assert!(h.editor.prompt().is_some());
    let _ = h.send(Input::Drag { window, x: 0., y: 0. });
    assert_eq!(h.keys("C-g").state(), "|abcdef\n¦ghix");
}
