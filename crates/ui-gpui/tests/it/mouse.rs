//! 押したものと引いたものを、編集器への入力に直す。

use editor::{Action, Axis, Border, BorderId, BufferId, Cells, Edge, Frame, Input, Rect, WindowId};
use gpui::MouseButton::{self, Left, Middle, Right};
use settings::Settings;
use testkit::Harness;
use ui_gpui::input::mouse::{Drag, Press};
use ui_gpui::layout::geometry::{Geometry, Hit};

const W: WindowId = WindowId(3);
const B: BufferId = BufferId(5);
const CELLS: Cells = Cells { tab_width: 4 };
const G: Geometry = Geometry { width: 400., height: 100., tab_scroll: 0. };

fn border() -> Border {
    let rect = Rect { x: 50., y: 0., width: 0., height: 100. };
    Border { id: BorderId::Dock(Edge::Left), axis: Axis::Row, rect }
}

fn press(button: MouseButton, clicks: usize, hit: Hit) -> (Option<Drag>, String) {
    let (drag, input) = Press { button, x: 1., y: 2., clicks, has_shift: false }.on(hit);
    (drag, input.map_or(String::new(), |input| format!("{input:?}")))
}

fn text(input: Input) -> String {
    format!("{input:?}")
}

#[test]
fn a_press_becomes_an_input() {
    let act = |window, action| text(Input::Press { window, action });
    let click = Input::Click { window: W, x: 1., y: 2., extend: false, clicks: 2 };
    assert_eq!(press(Left, 2, Hit::Text(W)), (Some(Drag::Select(W)), text(click)));
    assert_eq!(press(Right, 1, Hit::Text(W)), (None, act(Some(W), Action::Command("yank"))));
    assert_eq!(press(Middle, 1, Hit::Text(W)), (None, String::new()));
    let grab = Drag::Thumb { window: W, grab: 4. };
    assert_eq!(press(Left, 1, Hit::Thumb { window: W, grab: 4. }), (Some(grab), String::new()));
    assert_eq!(press(Left, 1, Hit::Border(border())), (Some(Drag::Border(border())), String::new()));
    let reset = Input::ResetBorder { border: border().id };
    assert_eq!(press(Left, 2, Hit::Border(border())), (None, text(reset)), "2 度押したら、戻す");
    assert_eq!(press(Left, 1, Hit::Tab(B)), (Some(Drag::Tab(B)), act(None, Action::Show(B))));
    for (button, hit) in [(Left, Hit::CloseTab(B)), (Middle, Hit::Tab(B)), (Middle, Hit::CloseTab(B))] {
        assert_eq!(press(button, 1, hit), (None, act(None, Action::Close(B))));
    }
    assert_eq!(press(Left, 1, Hit::Candidate(7)), (None, "Candidate(Accept(7))".into()));
    assert_eq!(press(Right, 1, Hit::Candidate(7)), (None, String::new()));
}

#[test]
fn a_drag_becomes_an_input() {
    let settings = Settings { show_file_tabs: true, ..Settings::default() };
    let mut h = Harness::with_settings(settings);
    h.open("a.txt", "|");
    h.open("b.txt", "|");
    let mut frame: Frame = h.frame();
    let bar = frame.tabs.as_mut().expect("tabs");
    bar.rect.width = 400.;
    let ids: Vec<_> = bar.tabs.iter().map(|t| t.buffer).collect();
    let to =
        |drag: &Drag, x, is_done| drag.to((x, 8.), is_done, &frame, &G, &CELLS).map_or(String::new(), text);
    let select = Drag::Select(W);
    assert_eq!(to(&select, 9., false), text(Input::Drag { window: W, x: 9., y: 8. }));
    assert_eq!(to(&select, 9., true), text(Input::Release));
    let moved = |is_done| text(Input::DragBorder { border: border().id, at: 9., is_done });
    let held = Drag::Border(border());
    assert_eq!([to(&held, 9., false), to(&held, 9., true)], [moved(false), moved(true)]);
    let tab = Drag::Tab(ids[0]);
    assert_eq!(to(&tab, 0., false), "", "動いていなければ、何も頼まない");
    let last = Input::MoveTab { buffer: ids[0], to: ids.len() - 1 };
    assert_eq!((to(&tab, 399., false), to(&tab, 399., true)), (text(last), String::new()));
    assert_eq!(to(&Drag::Thumb { window: WindowId(99), grab: 0. }, 1., false), "", "もう無いペイン");
}
